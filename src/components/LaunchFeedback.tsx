import { AlertCircle, CheckCircle2, LoaderCircle, Play } from "lucide-react";

export function PlayButton({ disabled, launching, onClick }: {
  disabled: boolean; launching: boolean; onClick: () => void;
}) {
  return <button className="primary-button play-button" disabled={disabled} onClick={onClick}>
    {launching ? <LoaderCircle size={17} className="animate-spin" /> : <Play size={16} fill="currentColor" />}
    {launching ? "Launching…" : "Play"}
  </button>;
}

export function LaunchFeedback({ notice }: { notice?: { text: string; error: boolean } }) {
  if (!notice) return null;
  return <p className={`message ${notice.error ? "error-message" : "success-message"}`} role={notice.error ? "alert" : "status"}>
    {notice.error ? <AlertCircle size={17} /> : <CheckCircle2 size={17} />}<span>{notice.text}</span>
  </p>;
}
