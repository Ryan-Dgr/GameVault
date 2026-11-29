//! Additive SQLite schema, session checkpoints, bounded detail retention, read-only summaries.
use crate::session::{
    GameStats, PeriodStats, ProcessMatch, SessionJob, SessionRecord, StatsReport, TelemetrySample,
    now,
};
use rusqlite::{Connection, OptionalExtension, params};
use std::{path::Path, time::Duration};

const SCHEMA_VERSION: u32 = 3;
const V2_SCHEMA: &str = r#"CREATE TABLE IF NOT EXISTS sessions (
            id TEXT PRIMARY KEY, game_id TEXT NOT NULL, game_name TEXT NOT NULL, platform TEXT NOT NULL,
            status TEXT NOT NULL, helper_pid INTEGER NOT NULL, helper_started INTEGER NOT NULL,
            started_at REAL, ended_at REAL, last_seen REAL, duration REAL NOT NULL DEFAULT 0,
            method TEXT NOT NULL, limitations TEXT NOT NULL, ended_normally INTEGER,
            avg_cpu REAL, peak_ram REAL, avg_gpu REAL
          );
          CREATE UNIQUE INDEX IF NOT EXISTS one_active_session ON sessions(game_id) WHERE status IN ('pending','running');
          CREATE TABLE IF NOT EXISTS samples(session_id TEXT NOT NULL, timestamp REAL NOT NULL,
            game_cpu REAL, game_ram REAL, system_cpu REAL, system_ram REAL, gpu REAL, gpu_memory REAL,
            PRIMARY KEY(session_id,timestamp));
          CREATE INDEX IF NOT EXISTS sample_time ON samples(timestamp);
          CREATE TABLE IF NOT EXISTS storage(game_id TEXT PRIMARY KEY, root TEXT NOT NULL, bytes REAL NOT NULL,
            measured_at REAL NOT NULL, skipped INTEGER NOT NULL, partial INTEGER NOT NULL,revision TEXT NOT NULL DEFAULT '');"#;

pub fn open(path: &Path) -> Result<Connection, String> {
    let data = path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    std::fs::create_dir_all(data).map_err(|error| error.to_string())?;
    let mut connection = Connection::open(path).map_err(|error| error.to_string())?;
    connection
        .busy_timeout(Duration::from_secs(5))
        .map_err(|error| error.to_string())?;
    while schema_version(&connection)? < SCHEMA_VERSION {
        // Serialize migration and its backup across the UI and tracker.
        let tx = connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|error| error.to_string())?;
        let version = schema_version(&tx)?;
        if version == SCHEMA_VERSION {
            break;
        }
        if version != 0 {
            backup_schema(path, data, version)?;
        }
        let target = if version == 1 {
            tx.execute_batch("ALTER TABLE storage ADD COLUMN revision TEXT NOT NULL DEFAULT '';")
                .map_err(|error| error.to_string())?;
            2
        } else {
            if version == 0 {
                tx.execute_batch(V2_SCHEMA)
                    .map_err(|error| error.to_string())?;
            }
            let id = crate::device::load_or_create(data)?;
            let offset = local_offset(&tx, now())?;
            tx.execute_batch(
                "ALTER TABLE sessions ADD COLUMN device_id TEXT NOT NULL DEFAULT '';
                ALTER TABLE sessions ADD COLUMN tz_offset_minutes INTEGER NOT NULL DEFAULT 0;
                ALTER TABLE sessions ADD COLUMN updated_at REAL;
                ALTER TABLE sessions ADD COLUMN synced_at REAL;",
            )
            .map_err(|error| error.to_string())?;
            tx.execute("UPDATE sessions SET device_id=?1, tz_offset_minutes=?2, updated_at=COALESCE(last_seen,started_at)", params![id,offset])
                .map_err(|error| error.to_string())?;
            SCHEMA_VERSION
        };
        tx.pragma_update(None, "user_version", target)
            .map_err(|error| error.to_string())?;
        tx.commit().map_err(|error| error.to_string())?;
    }
    Ok(connection)
}

fn schema_version(connection: &Connection) -> Result<u32, String> {
    let version = connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(|error| error.to_string())?;
    if version > SCHEMA_VERSION {
        return Err("Statistics database was created by a newer GameVault version".into());
    }
    Ok(version)
}

fn backup_schema(path: &Path, data: &Path, version: u32) -> Result<(), String> {
    let backup = path.with_extension(format!("v{version}.backup.sqlite3"));
    if backup.exists() {
        return Ok(());
    }
    // The migration transaction holds a write reservation but has made no changes.
    // A separate connection can snapshot the last committed schema into an atomic backup.
    let source = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|error| error.to_string())?;
    let temp = tempfile::NamedTempFile::new_in(data)
        .map_err(|error| error.to_string())?
        .into_temp_path();
    source
        .execute("VACUUM INTO ?1", [temp.to_string_lossy().as_ref()])
        .map_err(|error| format!("Could not back up schema v{version}: {error}"))?;
    std::fs::OpenOptions::new()
        .write(true)
        .open(&temp)
        .and_then(|file| file.sync_all())
        .map_err(|error| error.to_string())?;
    temp.persist_noclobber(backup)
        .map_err(|error| error.to_string())?;
    Ok(())
}

fn local_offset(connection: &Connection, timestamp: f64) -> Result<i32, String> {
    connection
        .query_row(
            "SELECT (unixepoch(?1,'unixepoch','localtime') - unixepoch(?1,'unixepoch')) / 60",
            [timestamp.floor()],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())
}
pub fn recover(connection: &Connection) -> Result<(), String> {
    let active: Vec<(String, u32, u64)> = connection.prepare("SELECT id,helper_pid,helper_started FROM sessions WHERE status IN ('pending','running')")
        .and_then(|mut q| q.query_map([], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?.collect()).map_err(|e| e.to_string())?;
    for (id, pid, start) in active {
        if !crate::session::process_alive(pid, start) {
            connection.execute("UPDATE sessions SET status='interrupted', ended_at=last_seen, updated_at=?2, limitations=limitations || ' Tracker interrupted; duration stops at the last saved observation.' WHERE id=?1 AND status IN ('pending','running')", params![id,now()]).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub fn reserve(
    connection: &Connection,
    job: &SessionJob,
    device_id: &str,
    pid: u32,
    start: u64,
) -> Result<(), String> {
    recover(connection)?;
    let (method, limitation) = match job.matcher {
        ProcessMatch::Exact(_) => (
            "exactExecutable",
            "Only newly observed instances of the configured executable are counted. Exit cause is unknown.",
        ),
        ProcessMatch::Directory(_) => (
            "installDirectory",
            "Heuristic: newly observed non-launcher executables inside the install folder. Multi-process games may be approximate. Exit cause is unknown.",
        ),
    };
    let timestamp = now();
    let offset = local_offset(connection, timestamp)?;
    connection.execute("INSERT INTO sessions(id,game_id,game_name,platform,status,helper_pid,helper_started,method,limitations,device_id,tz_offset_minutes,updated_at) VALUES(?1,?2,?3,?4,'pending',?5,?6,?7,?8,?9,?10,?11)", params![job.id,job.game_id,job.game_name,job.platform,pid,start,method,limitation,device_id,offset,timestamp]).map_err(|e| format!("A tracker may already be active for this game, or statistics could not be saved: {e}"))?;
    Ok(())
}

pub fn checkpoint(
    connection: &mut Connection,
    id: &str,
    started: f64,
    last_seen: f64,
    duration: f64,
    samples: &[TelemetrySample],
) -> Result<(), String> {
    let tx = connection.transaction().map_err(|e| e.to_string())?;
    let offset = local_offset(&tx, started)?;
    let updated = tx.execute("UPDATE sessions SET status='running',started_at=?2,last_seen=?3,duration=?4,tz_offset_minutes=CASE WHEN started_at IS NULL THEN ?5 ELSE tz_offset_minutes END,updated_at=?6 WHERE id=?1 AND status IN ('pending','running') AND duration<=?4", params![id,started,last_seen,duration,offset,now()]).map_err(|e| e.to_string())?;
    if updated == 0 {
        return Ok(());
    }
    {
        let mut insert = tx
            .prepare_cached("INSERT OR IGNORE INTO samples VALUES(?1,?2,?3,?4,?5,?6,?7,?8)")
            .map_err(|e| e.to_string())?;
        for sample in samples {
            insert
                .execute(params![
                    id,
                    sample.timestamp,
                    sample.game_cpu_percent,
                    sample.game_ram_bytes,
                    sample.system_cpu_percent,
                    sample.system_ram_bytes,
                    sample.gpu_percent,
                    sample.gpu_memory_bytes
                ])
                .map_err(|e| e.to_string())?;
        }
    }
    tx.commit().map_err(|e| e.to_string())
}

pub fn finish(
    connection: &Connection,
    id: &str,
    status: &str,
    cpu: Option<f64>,
    ram: Option<f64>,
    gpu: Option<f64>,
) -> Result<(), String> {
    connection.execute("UPDATE sessions SET status=?2,ended_at=last_seen,avg_cpu=?3,peak_ram=?4,avg_gpu=?5,updated_at=?6 WHERE id=?1 AND status IN ('pending','running')", params![id,status,cpu,ram,gpu,now()]).map_err(|e| e.to_string())?;
    // Keep summaries indefinitely; retain at most 30 days / 100,000 detailed samples globally.
    connection
        .execute(
            "DELETE FROM samples WHERE timestamp < ?1",
            [now() - 30.0 * 86400.0],
        )
        .map_err(|e| e.to_string())?;
    connection.execute("DELETE FROM samples WHERE rowid NOT IN (SELECT rowid FROM samples ORDER BY timestamp DESC LIMIT 100000)", []).map_err(|e| e.to_string())?;
    Ok(())
}

fn periods(
    connection: &Connection,
    format: &str,
    modifier: &str,
    limit: u32,
) -> Result<Vec<PeriodStats>, String> {
    connection.prepare("SELECT strftime(?1,started_at,'unixepoch',?2),SUM(duration) FROM sessions WHERE started_at IS NOT NULL GROUP BY 1 ORDER BY 1 DESC LIMIT ?3")
        .and_then(|mut query| query.query_map(params![format, modifier, limit], |row| Ok(PeriodStats { period: row.get(0)?, seconds: row.get(1)? }))?.collect())
        .map_err(|error| error.to_string())
}

pub fn report(connection: &Connection) -> Result<StatsReport, String> {
    recover(connection)?;
    let (seconds, count): (f64, u32) = connection
        .query_row(
            "SELECT COALESCE(SUM(duration),0),COUNT(*) FROM sessions WHERE started_at IS NOT NULL",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|e| e.to_string())?;
    let games = connection.prepare("SELECT game_id,game_name,SUM(duration),COUNT(*),MAX(COALESCE(last_seen,started_at)) FROM sessions WHERE started_at IS NOT NULL GROUP BY game_id ORDER BY SUM(duration) DESC")
        .and_then(|mut q| q.query_map([], |r| Ok(GameStats{game_id:r.get(0)?,name:r.get(1)?,seconds:r.get(2)?,sessions:r.get(3)?,last_played:r.get(4)?}))?.collect()).map_err(|e| e.to_string())?;
    let recent = connection.prepare("SELECT id,game_id,game_name,platform,status,started_at,ended_at,duration,method,limitations,ended_normally,avg_cpu,peak_ram,avg_gpu,device_id,tz_offset_minutes,updated_at,synced_at FROM sessions ORDER BY COALESCE(started_at,last_seen,0) DESC,rowid DESC LIMIT 50")
        .and_then(|mut q| q.query_map([], |r| Ok(SessionRecord{id:r.get(0)?,game_id:r.get(1)?,game_name:r.get(2)?,platform:r.get(3)?,status:r.get(4)?,started_at:r.get(5)?,ended_at:r.get(6)?,duration_seconds:r.get(7)?,tracking_method:r.get(8)?,limitations:r.get(9)?,ended_normally:r.get(10)?,avg_cpu_percent:r.get(11)?,peak_ram_bytes:r.get(12)?,avg_gpu_percent:r.get(13)?,device_id:r.get(14)?,tz_offset_minutes:r.get(15)?,updated_at:r.get(16)?,synced_at:r.get(17)?,avg_fps:None,low_fps:None}))?.collect()).map_err(|e| e.to_string())?;
    Ok(StatsReport {
        total_seconds: seconds,
        total_sessions: count,
        average_seconds: if count > 0 {
            seconds / f64::from(count)
        } else {
            0.0
        },
        games,
        daily: periods(connection, "%Y-%m-%d", "localtime", 30)?,
        weekly: periods(connection, "%G-W%V", "localtime", 12)?,
        monthly: periods(connection, "%Y-%m", "localtime", 12)?,
        recent,
    })
}

pub fn active_for(connection: &Connection, game: &str) -> Result<Option<String>, String> {
    connection
        .query_row(
            "SELECT id FROM sessions WHERE game_id=?1 AND status IN ('pending','running')",
            [game],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn period_buckets_follow_local_midnight_and_iso_week_years() {
        let directory = tempfile::tempdir().unwrap();
        let db = open(&directory.path().join("stats.db")).unwrap();
        // 2024-12-29 23:30 UTC is Monday in UTC+01, and 2024-12-31 23:30 is January there.
        db.execute_batch("INSERT INTO sessions(id,game_id,game_name,platform,status,helper_pid,helper_started,method,limitations,started_at,duration)
            VALUES ('a','g','Game','manual','completed',0,0,'exact','',unixepoch('2024-12-29 23:30:00'),20),
                   ('b','g','Game','manual','completed',0,0,'exact','',unixepoch('2024-12-31 23:30:00'),40);").unwrap();
        let days = periods(&db, "%Y-%m-%d", "+01:00", 30).unwrap();
        assert_eq!(
            days.iter()
                .map(|row| row.period.as_str())
                .collect::<Vec<_>>(),
            ["2025-01-01", "2024-12-30"]
        );
        let weeks = periods(&db, "%G-W%V", "+01:00", 12).unwrap();
        assert_eq!(weeks.len(), 1);
        assert_eq!(weeks[0].period, "2025-W01");
        assert_eq!(weeks[0].seconds, 60.0);
        assert_eq!(
            periods(&db, "%Y-%m", "+01:00", 12).unwrap()[0].period,
            "2025-01"
        );
        let expected: String = db
            .query_row(
                "SELECT date('2024-12-31 23:30:00','localtime')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(report(&db).unwrap().daily[0].period, expected);
    }
    #[test]
    fn migrations_checkpoints_and_duplicate_protection() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("stats.db");
        let mut db = open(&path).unwrap();
        let job = SessionJob {
            id: "test".into(),
            game_id: "manual:1".into(),
            game_name: "Real fixture".into(),
            platform: "manual".into(),
            matcher: ProcessMatch::Exact("C:/game.exe".into()),
            telemetry: false,
            interval_secs: 2,
        };
        let mut system = sysinfo::System::new();
        let pid = std::process::id();
        system.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
        let start = system
            .process(sysinfo::Pid::from_u32(pid))
            .unwrap()
            .start_time();
        let device = crate::device::load_or_create(dir.path()).unwrap();
        reserve(&db, &job, &device, pid, start).unwrap();
        assert!(reserve(&db, &job, &device, pid, start).is_err());
        checkpoint(&mut db, "test", 1700000000.0, 1700000060.0, 60.0, &[]).unwrap();
        checkpoint(&mut db, "test", 1700000000.0, 1700000020.0, 20.0, &[]).unwrap();
        finish(&db, "test", "completed", None, None, None).unwrap();
        checkpoint(&mut db, "test", 1700000000.0, 1700000070.0, 70.0, &[]).unwrap();
        assert_eq!(report(&db).unwrap().total_seconds, 60.0);
        assert_eq!(report(&db).unwrap().games[0].last_played, 1700000060.0);
        assert_eq!(report(&open(&path).unwrap()).unwrap().total_sessions, 1);
    }
    #[test]
    fn interrupted_sessions_stop_at_last_checkpoint() {
        let dir = tempfile::tempdir().unwrap();
        let db = open(&dir.path().join("stats.db")).unwrap();
        db.execute("INSERT INTO sessions(id,game_id,game_name,platform,status,helper_pid,helper_started,started_at,last_seen,duration,method,limitations) VALUES('x','g','Game','manual','running',0,0,1000,1010,10,'exact','unknown')",[]).unwrap();
        recover(&db).unwrap();
        let stats = report(&db).unwrap();
        assert_eq!(stats.recent[0].status, "interrupted");
        assert_eq!(stats.total_seconds, 10.0);
        assert_eq!(stats.recent[0].ended_at, Some(1010.0));
        assert!(stats.recent[0].updated_at.is_some());
    }
    #[test]
    fn additive_migration_keeps_storage_and_writes_a_backup() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("stats.db");
        let db = Connection::open(&path).unwrap();
        db.execute_batch("CREATE TABLE storage(game_id TEXT PRIMARY KEY,root TEXT NOT NULL,bytes REAL NOT NULL,measured_at REAL NOT NULL,skipped INTEGER NOT NULL,partial INTEGER NOT NULL);INSERT INTO storage VALUES('g','C:/Games',123,1,0,0);PRAGMA user_version=1;").unwrap();
        db.execute_batch(V2_SCHEMA).unwrap();
        drop(db);
        let db = open(&path).unwrap();
        let bytes: f64 = db
            .query_row("SELECT bytes FROM storage WHERE game_id='g'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(bytes, 123.0);
        assert!(path.with_extension("v1.backup.sqlite3").is_file());
    }

    #[test]
    fn migrates_v04_sessions_samples_and_storage_with_a_v2_backup() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("statistics.sqlite3");
        let previous = Connection::open(&path).unwrap();
        previous.execute_batch(V2_SCHEMA).unwrap();
        previous.execute_batch(
            "PRAGMA user_version=2;
            INSERT INTO sessions VALUES('played','g','Game','steam','completed',0,0,1000,1100,1100,100,'installDirectory','',NULL,15,512,NULL);
            INSERT INTO sessions VALUES('attempt','g','Game','steam','notDetected',0,0,NULL,NULL,NULL,0,'installDirectory','',NULL,NULL,NULL,NULL);
            INSERT INTO samples VALUES('played',1100,15,512,NULL,NULL,NULL,NULL);
            INSERT INTO storage VALUES('g','C:/Games',1024,1100,0,0,'v04');"
        ).unwrap();
        drop(previous);

        let db = open(&path).unwrap();
        let device = crate::device::load_or_create(directory.path()).unwrap();
        let report = report(&db).unwrap();
        assert_eq!(report.total_sessions, 1);
        assert_eq!(report.total_seconds, 100.0);
        assert_eq!(report.recent[0].device_id, device);
        assert_eq!(report.recent[0].updated_at, Some(1100.0));
        assert_eq!(
            report.recent[0].tz_offset_minutes,
            local_offset(&db, now()).unwrap()
        );
        assert_eq!(report.recent[0].synced_at, None);
        assert_eq!(report.recent[0].avg_gpu_percent, None);
        assert_eq!(report.recent[1].updated_at, None);
        assert_eq!(schema_version(&db).unwrap(), 3);
        for check_db in [
            &db,
            &Connection::open(path.with_extension("v2.backup.sqlite3")).unwrap(),
        ] {
            let ram: f64 = check_db
                .query_row(
                    "SELECT game_ram FROM samples WHERE session_id='played'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            let revision: String = check_db
                .query_row(
                    "SELECT revision FROM storage WHERE game_id='g'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(ram, 512.0);
            assert_eq!(revision, "v04");
        }
        let backup = Connection::open(path.with_extension("v2.backup.sqlite3")).unwrap();
        assert_eq!(schema_version(&backup).unwrap(), 2);
        db.pragma_update(None, "user_version", 4).unwrap();
        assert!(open(&path).err().unwrap().contains("newer"));
    }
}
