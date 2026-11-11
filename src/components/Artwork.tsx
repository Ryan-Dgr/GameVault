import { useEffect, useState } from "react";
import { Gamepad2, LoaderCircle } from "lucide-react";
import { artworkService } from "../services/artwork";
import type { Game } from "../services/library";

export function Artwork({ game, large = false }: { game: Game; large?: boolean }) {
  const [revision, setRevision] = useState(0);
  const [image, setImage] = useState<{ id: string; url: string | null } | null>(null);
  const [loading, setLoading] = useState(true);
  const [visible, setVisible] = useState(large);
  const [element, setElement] = useState<HTMLDivElement | null>(null);
  useEffect(() => artworkService.subscribe(game.id, () => setRevision(value => value + 1)), [game.id]);
  useEffect(() => {
    if (large || !element) return;
    const observer = new IntersectionObserver(entries => {
      if (entries.some(entry => entry.isIntersecting)) { setVisible(true); observer.disconnect(); }
    }, { rootMargin: "160px" });
    observer.observe(element); return () => observer.disconnect();
  }, [element, large]);
  useEffect(() => {
    if (!visible) return;
    let active = true; setLoading(true); setImage(null);
    artworkService.load(game.id, large ? "hero" : "cover").then(result => {
      if (active) setImage({ id: game.id, url: result.url });
    }).catch(() => { if (active) setImage({ id: game.id, url: null }); })
      .finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [game.id, large, revision, visible]);
  const url = image?.id === game.id ? image.url : null;
  return <div ref={setElement} className={`artwork ${large ? "artwork-large" : ""}`}>
    {url ? <img src={url} alt={`${game.name} artwork`} decoding="async" onError={() => setImage({ id: game.id, url: null })} /> : <><Gamepad2 size={32} strokeWidth={1} aria-hidden="true" /><span>{game.name}</span></>}
    {loading && visible && <LoaderCircle size={14} className="artwork-loading animate-spin" aria-label="Loading artwork" />}
  </div>;
}
