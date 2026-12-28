import {
  Cpu,
  FileDown,
  FileUp,
  Gamepad2,
  Layers3,
  MonitorSmartphone,
  Rocket,
  SlidersHorizontal,
  Sparkles,
} from "lucide-react";

import { BUILTIN_PROFILE_DEFINITIONS } from "../lib/profiles";
import type { SettingsSnapshot } from "../lib/types";

interface ProfilesPageProps {
  snapshot: SettingsSnapshot;
  disabled: boolean;
  previewOnly: boolean;
  working: string | null;
  onApply: (profileId: string) => void;
  onImport: () => void;
  onExport: () => void;
}

const PROFILE_ICONS = {
  ps5_pro: Gamepad2,
  series_x: MonitorSmartphone,
  series_s: Layers3,
  low_spec_8gb: Cpu,
  high_end_pc: Rocket,
} as const;

export function ProfilesPage({
  snapshot,
  disabled,
  previewOnly,
  working,
  onApply,
  onImport,
  onExport,
}: ProfilesPageProps) {
  const verifiedId =
    snapshot.baseline.presetId && !snapshot.baseline.presetName.includes("unverified")
      ? snapshot.baseline.presetId
      : null;
  const verifiedProfile = BUILTIN_PROFILE_DEFINITIONS.find((profile) => profile.id === verifiedId);
  const modifiedLabel =
    !verifiedId && snapshot.baseline.presetId
      ? snapshot.baseline.presetName.replace(" (unverified stamp)", "")
      : null;
  const locked = disabled || previewOnly || working !== null;

  return (
    <section className="page profiles-page" aria-labelledby="profiles-title">
      <div className="page-heading profiles-heading">
        <div>
          <div className="eyebrow">LMB PROFILES</div>
          <h1 id="profiles-title">Start from a proven setup.</h1>
          <p className="page-heading__subtitle">
            Profiles are LMB’s graphics starting points. Pick one in a click, or carry your own
            tuning between machines as a portable file.
          </p>
        </div>
        <button
          type="button"
          className="button button--quiet profiles-import"
          onClick={onImport}
          disabled={locked}
        >
          <FileUp size={16} aria-hidden="true" />
          Import profile
        </button>
      </div>

      <div className={`profile-status${verifiedProfile ? " is-builtin" : " is-modified"}`}>
        <div className="profile-status__icon" aria-hidden="true">
          {verifiedProfile ? <Sparkles size={18} /> : <SlidersHorizontal size={18} />}
        </div>
        <div>
          <span className="profile-status__label">
            {verifiedProfile ? "ACTIVE LMB PROFILE" : "CURRENT PROFILE"}
          </span>
          <strong>
            {verifiedProfile ? verifiedProfile.name : `${modifiedLabel ?? "Modified"} profile`}
          </strong>
          <p>
            {verifiedProfile
              ? verifiedProfile.description
              : modifiedLabel
                ? `Your current quality values no longer match the saved ${modifiedLabel} preset stamp. That is normal after manual tuning — export them to keep the result.`
                : "Your quality values don’t match a saved built-in preset. That is normal after importing a custom profile or tuning LMB by hand."}
          </p>
        </div>
        <span className="profile-status__badge">
          {verifiedProfile ? "Verified by stamp" : "Custom / modified"}
        </span>
      </div>

      <div className="profile-grid" aria-label="Built-in LMB profiles">
        {BUILTIN_PROFILE_DEFINITIONS.map((profile) => {
          const Icon = PROFILE_ICONS[profile.id as keyof typeof PROFILE_ICONS] ?? Gamepad2;
          const active = verifiedProfile?.id === profile.id;
          return (
            <article
              className={`profile-card${active ? " is-active" : ""}`}
              key={profile.id}
              aria-labelledby={`profile-${profile.id}`}
            >
              <div className="profile-card__top">
                <span className="profile-card__icon" aria-hidden="true">
                  <Icon size={20} />
                </span>
                {active && <span className="profile-card__current">CURRENT</span>}
              </div>
              <h2 id={`profile-${profile.id}`}>{profile.name}</h2>
              <span className="profile-card__tagline">{profile.tagline}</span>
              <p>{profile.description}</p>
              <button
                type="button"
                className={`button profile-card__apply${active ? " button--quiet" : " button--primary"}`}
                disabled={locked || active}
                onClick={() => onApply(profile.id)}
              >
                {active ? "Current profile" : `Apply ${profile.name}`}
              </button>
            </article>
          );
        })}
      </div>

      <div className="profile-bottom-grid">
        <section className="profile-modified" aria-labelledby="modified-profile-title">
          <div className="profile-modified__icon" aria-hidden="true">
            <SlidersHorizontal size={20} />
          </div>
          <div>
            <span className="profile-status__label">
              {verifiedProfile ? "PORTABLE PROFILE" : "YOUR MODIFIED PROFILE"}
            </span>
            <h2 id="modified-profile-title">
              {verifiedProfile
                ? "Keep this setup in a file."
                : modifiedLabel
                  ? `Modified from ${modifiedLabel}`
                  : "Take your tuning with you."}
            </h2>
            <p>
              {verifiedProfile
                ? "Export a TOML copy of your current setup to keep or import later. It includes LMB’s portable graphics, display/HDR, controls and HUD values, but leaves out machine paths and unsupported fields."
                : "Export your current tuning as a portable TOML profile that LMB or Sobia can import again. Exporting keeps LMB’s portable graphics, display/HDR, controls and HUD values, but leaves out machine paths and unsupported fields."}
            </p>
          </div>
          <div className="profile-modified__actions">
            <button
              type="button"
              className="button button--primary"
              onClick={onExport}
              disabled={locked}
            >
              <FileDown size={16} aria-hidden="true" />
              Export profile
            </button>
            <button
              type="button"
              className="button button--quiet"
              onClick={onImport}
              disabled={locked}
            >
              <FileUp size={16} aria-hidden="true" />
              Import
            </button>
          </div>
        </section>
        <aside className="profile-safety" aria-label="How profile changes are applied">
          <h2>Safe by design</h2>
          <ul>
            <li>Applying a built-in profile changes only quality values owned by that preset.</li>
            <li>
              Your HDR targets, window choices, paths, controls and startup overrides stay put.
            </li>
            <li>
              Imported files apply only their portable values, which may include display/HDR,
              controls and HUD fields present in the file. Paths and unsupported fields are ignored.
              Exports are not a full backup of <code>lmb.toml</code>.
            </li>
            <li>The original file is backed up before any profile is applied.</li>
          </ul>
        </aside>
      </div>

      {working && (
        <div className="profile-working" role="status" aria-live="polite">
          {working}
        </div>
      )}
      {previewOnly && (
        <p className="profile-readonly" role="note">
          Profile changes are disabled in this browser preview. Open the Sobia desktop app to apply,
          export, and import real LMB profiles; the preview uses synthetic settings.
        </p>
      )}
      {!snapshot.editable && (
        <p className="profile-readonly" role="note">
          Profiles are read-only while this Sobia snapshot is read-only. Reload after LMB closes or
          choose a supported install.
        </p>
      )}
    </section>
  );
}
