import { ArrowRight, FileCheck2, FolderOpen, LockKeyhole, ShieldCheck } from "lucide-react";

interface WelcomeScreenProps {
  busy: boolean;
  error: string | null;
  onChooseFolder: () => void;
}

export function WelcomeScreen({ busy, error, onChooseFolder }: WelcomeScreenProps) {
  return (
    <div className="welcome-screen">
      <header className="welcome-topbar">
        <div className="brand">
          <img src="/sobia-mark.svg" alt="" className="brand__mark" width="38" height="38" />
          <span className="brand__copy">
            <span className="brand__name">Sobia</span>
            <span className="brand__tag">LMB studio</span>
          </span>
        </div>
        <span className="welcome-version">v0.1 · preview</span>
      </header>

      <main className="welcome-main">
        <section className="welcome-copy">
          <div className="eyebrow">YOUR LMB. YOUR SETTINGS. QUIETER.</div>
          <h1>
            A calmer way to
            <br />
            <span>tune your game.</span>
          </h1>
          <p>
            Sobia is a separate settings studio and launcher for Larp More Better. Choose your
            prepared LMB folder to get a clear, themeable layer over the settings file LMB already
            uses.
          </p>
          <div className="welcome-actions">
            <button
              type="button"
              className="button button--primary button--large"
              onClick={onChooseFolder}
              disabled={busy}
            >
              <FolderOpen size={18} aria-hidden="true" />
              {busy ? "Checking folder…" : "Choose your LMB folder"}
              <ArrowRight size={16} aria-hidden="true" />
            </button>
            <span className="welcome-hint">LMB 0.9.1 on Windows · first supported contract</span>
          </div>
          {error && (
            <div className="welcome-error" role="alert">
              <strong>That folder couldn’t be opened.</strong>
              <span>{error}</span>
            </div>
          )}
          <div className="welcome-assurances">
            <span>
              <ShieldCheck size={15} aria-hidden="true" />
              Local only
            </span>
            <span>
              <FileCheck2 size={15} aria-hidden="true" />
              Keeps unknowns &amp; comments
            </span>
            <span>
              <LockKeyhole size={15} aria-hidden="true" />
              Lock-aware writes
            </span>
          </div>
        </section>

        <aside className="welcome-art" aria-label="Preview of Sobia's settings interface">
          <div className="welcome-art__halo" aria-hidden="true" />
          <div className="welcome-preview">
            <div className="welcome-preview__head">
              <span>DISPLAY &amp; HDR</span>
              <span className="status-pill is-good">HDR on</span>
            </div>
            <h2>Scene luminance, kept clear.</h2>
            <div className="welcome-preview__values">
              <div>
                <strong>1532</strong>
                <span>Peak · nits</span>
              </div>
              <div>
                <strong>203</strong>
                <span>Scene · nits</span>
              </div>
              <div>
                <strong>0.000</strong>
                <span>Black floor</span>
              </div>
            </div>
            <div className="welcome-preview__rows" aria-hidden="true">
              <div>
                <span>HDR peak target</span>
                <span className="fake-switch" />
              </div>
              <div>
                <span>Scene paper white</span>
                <span className="fake-switch" />
              </div>
              <div>
                <span>Black floor</span>
                <span className="fake-switch fake-switch--off" />
              </div>
            </div>
            <div className="welcome-preview__footer">
              <span>PS5 Pro baseline</span>
              <span className="fake-play">Play</span>
            </div>
          </div>
        </aside>
      </main>

      <footer className="welcome-footer">
        <span>Not affiliated with the Larp More Better maintainers.</span>
        <span>GPL-3.0-or-later · Sobia contributors</span>
      </footer>
    </div>
  );
}
