import { AlertCircle, CheckCircle2, LoaderCircle, Play } from "lucide-react";

export function PlayButton({ disabled, launching, onClick }: {
  disabled: boolean; launching: boolean; onClick: () => void;
}) {
  return <button className="primary-button play-button" disabled={disabled} onClick={onClick}>
    {launching ? <LoaderCircle size={17} className="animate-spin" /> : <Play size={16} fill="currentColor" />}
    {launching ? "Launching…" : "Play"}
  </button>;
}

export type LaunchNotice = { text: string; error: boolean; offerShortcut?: boolean };

export function LaunchFeedback({ notice, onShortcut }: { notice?: LaunchNotice; onShortcut?: () => void }) {
  if (!notice) return null;
  return <div className={`message launch-feedback ${notice.error ? "error-message" : notice.offerShortcut ? "" : "success-message"}`}>
    {notice.error ? <AlertCircle size={17} aria-hidden="true" /> : !notice.offerShortcut && <CheckCircle2 size={17} aria-hidden="true" />}
    <span role={notice.error ? "alert" : "status"}>{notice.text}</span>
    {notice.offerShortcut && onShortcut && <button className="secondary-button" onClick={onShortcut}>Choose shortcut to run as administrator…</button>}
  </div>;
}
