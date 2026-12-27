import { ArrowRight, Palette, ShieldCheck } from "lucide-react";

import { useTheme } from "./theme/useTheme";
import "./styles/app.css";

export default function App() {
  const { theme } = useTheme();

  return (
    <div className="foundation">
      <header className="foundation__header">
        <div className="brand">
          <img src="/sobia-mark.svg" alt="" className="brand__mark" />
          <div>
            <div className="brand__name">Sobia</div>
            <div className="brand__sub">LMB settings studio</div>
          </div>
        </div>
        <span className="foundation__pill">
          <ShieldCheck size={15} aria-hidden="true" />
          Local-first preview
        </span>
      </header>
      <main className="foundation__main">
        <div className="foundation__eyebrow">
          <Palette size={16} aria-hidden="true" />
          Interface preview · {theme.name}
        </div>
        <h1>
          Your LMB setup,
          <br />
          <span>made calm.</span>
        </h1>
        <p>
          Sobia is a themeable settings studio and launch layer for Larp More Better. The foundation
          is ready; the LMB adapter and workspaces are on their way.
        </p>
        <div className="foundation__actions">
          <button type="button" className="button button--primary" disabled>
            Choose LMB folder
            <ArrowRight size={17} aria-hidden="true" />
          </button>
          <span>Adapter wiring lands in the next slice.</span>
        </div>
      </main>
    </div>
  );
}
