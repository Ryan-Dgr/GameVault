import { useCallback, useEffect, useRef, useState } from "react";
import { desktopService, type InstallProgress, type UpdaterStatus } from "../services/desktop";
import { errorMessage } from "../services/library";

export function useAppUpdater(startupReady: boolean, flush: () => Promise<void>) {
  const [status, setStatus] = useState<UpdaterStatus>();
  const [busy, setBusy] = useState<"checking" | "installing">();
  const [progress, setProgress] = useState<InstallProgress>();
  const [checkError, setCheckError] = useState("");
  const [installError, setInstallError] = useState("");
  const [dismissed, setDismissed] = useState<ReadonlySet<string>>(() => new Set());
  const operation = useRef(false);
  const startupChecked = useRef(false);

  const check = useCallback(async (silent = false) => {
    if (operation.current) return;
    operation.current = true;
    setBusy("checking");
    if (!silent) {
      setCheckError("");
      setInstallError("");
    }
    try {
      setStatus(await desktopService.checkUpdate());
      setCheckError("");
    } catch (error) {
      if (!silent) setCheckError(errorMessage(error));
    } finally {
      operation.current = false;
      setBusy(undefined);
    }
  }, []);

  useEffect(() => {
    if (!startupReady || startupChecked.current) return;
    const timer = window.setTimeout(() => {
      startupChecked.current = true;
      void check(true);
    }, 5000);
    return () => window.clearTimeout(timer);
  }, [startupReady, check]);

  const install = async () => {
    if (operation.current || !status?.availableVersion) return;
    operation.current = true;
    setBusy("installing");
    setInstallError("");
    setProgress(undefined);
    try {
      await flush();
      await desktopService.installUpdate(status.availableVersion, setProgress);
    } catch (error) {
      setInstallError(errorMessage(error));
      setBusy(undefined);
      operation.current = false;
    }
  };
  const availableVersion = status?.availableVersion;
  return {
    status, busy, progress, checkError, installError, check, install,
    showBanner: !!availableVersion && !dismissed.has(availableVersion),
    dismiss: () => {
      if (availableVersion) setDismissed(versions => new Set([...versions, availableVersion]));
    },
  };
}
