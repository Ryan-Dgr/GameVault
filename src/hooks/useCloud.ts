import { useEffect, useRef, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { call, errorMessage } from "../services/library";
import type { CloudPowerAction, CloudPowerResult, CloudStatus } from "../services/models";

export function useCloud(active: boolean) {
  const desktop = isTauri();
  const [ready, setReady] = useState(false);
  const [server, setServer] = useState("");
  const [connected, setConnected] = useState(false);
  const [status, setStatus] = useState<CloudStatus>();
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const [error, setError] = useState("");
  const credential = useRef("");
  const inFlight = useRef(false);

  useEffect(() => {
    if (!desktop || !active || ready) return;
    let cancelled = false;
    void call<string | null>("get_cloud_origin").then(value => {
      if (!cancelled) setServer(value ?? "");
    }).catch(reason => {
      if (!cancelled) setError(errorMessage(reason));
    }).finally(() => {
      if (!cancelled) setReady(true);
    });
    return () => { cancelled = true; };
  }, [desktop, active, ready]);

  async function run(operation: () => Promise<void>) {
    if (inFlight.current) return;
    inFlight.current = true;
    setBusy(true);
    setError("");
    setMessage("");
    try {
      await operation();
    } catch (reason) {
      setError(errorMessage(reason));
    } finally {
      inFlight.current = false;
      setBusy(false);
    }
  }

  function connect(token: string) {
    return run(async () => {
      setStatus(await call<CloudStatus>("cloud_connect", { server, token }));
      credential.current = token.trim();
      setConnected(true);
    });
  }

  function refresh() {
    return run(async () => {
      setStatus(undefined);
      setStatus(await call<CloudStatus>("cloud_status", { server, token: credential.current }));
    });
  }

  function power(action: CloudPowerAction) {
    return run(async () => {
      setStatus(undefined);
      const result = await call<CloudPowerResult>("cloud_power", { server, token: credential.current, action });
      setMessage(result === "wakeSent"
        ? "Wake packet sent. Refresh status after the PC has had time to boot."
        : "Shutdown queued. Refresh status to check PC reachability.");
    });
  }

  function disconnect() {
    if (inFlight.current) return;
    credential.current = "";
    setConnected(false);
    setStatus(undefined);
    setMessage("");
    setError("");
  }

  return { desktop, ready, server, setServer, connected, status, busy, message, error, connect, refresh, power, disconnect };
}
