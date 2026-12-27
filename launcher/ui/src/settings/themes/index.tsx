// Settings -> Look and colours (theme agent): choose the look (shell), change
// its colours with a live preview, text size, reset, and theme codes.
// Changes are a draft shown only in the preview until "Save" sends them
// through the theme adapter (the daemon writes the files, CONTRIBUTING.md rule 1).

import { useState, useSyncExternalStore } from "react";
import type { SkinV1 } from "../../core/skin";
import { findShell } from "../../shells/registry";
import { themeAdapter } from "../../theme/adapter";
import { activeSkin, setUserSkin, themeState } from "../../theme/apply";
import { ColourEditor } from "./ColourEditor";
import { LivePreview } from "./LivePreview";
import { FocusButton, Status } from "./parts";
import { ShareCode } from "./ShareCode";
import { ShellPicker } from "./ShellPicker";
import "./themes.css";

const TEXT_SIZES: [string, number][] = [
  ["Normal", 1],
  ["Large", 1.25],
  ["Larger", 1.5],
];

/** A saved skin gets its own name, so it never looks like the built-in one. */
function named(skin: SkinV1, shellName: string): SkinV1 {
  if (skin.name !== shellName) return skin;
  return { ...skin, name: `${shellName} (my colours)`.slice(0, 40) };
}

const same = (a: SkinV1, b: SkinV1) => JSON.stringify(a) === JSON.stringify(b);

export function ThemesSection() {
  const state = useSyncExternalStore(themeState.subscribe, themeState.get, themeState.get);
  const active = activeSkin(state);
  const [draft, setDraft] = useState<SkinV1 | null>(null);
  const [highlighted, setHighlighted] = useState<string | null>(null);
  const [message, setMessage] = useState<{ text: string; tone: "info" | "warning" } | null>(null);

  if (!active || !state.shellDefault) return null;
  const shell = findShell(active.shell);
  const shown = draft ?? active;
  const changed = draft !== null && !same(draft, active);

  const say = (result: { ok: boolean; message: string }) =>
    setMessage({ text: result.message, tone: result.ok ? "info" : "warning" });

  const save = async (skin: SkinV1): Promise<string> => {
    const result = await themeAdapter().save(named(skin, shell.name));
    say(result);
    if (result.ok) {
      setUserSkin(named(skin, shell.name));
      setDraft(null);
    }
    return result.message;
  };

  const reset = async () => {
    const result = await themeAdapter().reset();
    say(result);
    if (result.ok) {
      setUserSkin(null);
      setDraft(null);
    }
  };

  const chooseShell = async (id: string) => {
    if (id === active.shell) {
      setMessage({ text: `${shell.name} is already in use.`, tone: "info" });
      return;
    }
    say(await themeAdapter().setShell(id));
  };

  // The highlighted look plays live; otherwise the preview shows the draft.
  const other = highlighted && highlighted !== active.shell ? findShell(highlighted) : null;
  const preview = other
    ? { shellId: other.id, skin: other.defaultSkin, caption: `Preview: ${other.name}` }
    : { shellId: active.shell, skin: shown, caption: changed ? "Preview of your changes (not saved yet)" : `Preview: ${shell.name}` };

  return (
    <section className="themes" aria-labelledby="themes-title">
      <div className="themes-controls">
        {/* Settings shows the same words as the page title above; this one is for screen readers. */}
        <h2 id="themes-title" className="visually-hidden">
          Look and colours
        </h2>
        {state.safe && (
          <output className="themes-safe">
            The launcher is using its own colours because the chosen theme did not start. Choose a theme again to
            try it.
          </output>
        )}

        <h3 className="themes-heading">Look</h3>
        <ShellPicker
          activeShell={active.shell}
          onChoose={chooseShell}
          onHighlight={(id, focused) => setHighlighted((now) => (focused ? id : now === id ? null : now))}
        />

        <h3 className="themes-heading">Colours</h3>
        <ColourEditor skin={shown} onChange={setDraft} />

        <fieldset className="themes-group">
          <legend className="themes-heading">Text size</legend>
          <div className="themes-row">
          {TEXT_SIZES.map(([label, scale]) => (
            <FocusButton
              key={label}
              id={`themes-text-${scale}`}
              pressed={shown.textScale === scale}
              onSelect={() => setDraft({ ...shown, textScale: scale })}
            >
              {label}
            </FocusButton>
          ))}
          </div>
        </fieldset>

        <div className="themes-row themes-actions">
          <FocusButton id="themes-save" className="themes-button-primary" onSelect={() => void save(shown)}>
            Save
          </FocusButton>
          {changed && (
            <FocusButton id="themes-undo" onSelect={() => setDraft(null)}>
              Undo changes
            </FocusButton>
          )}
          <FocusButton id="themes-reset" onSelect={() => void reset()}>
            Reset to the look's own colours
          </FocusButton>
        </div>
        <Status text={changed ? "Not saved yet." : (message?.text ?? null)} tone={changed ? "info" : message?.tone} />

        <h3 className="themes-heading">Share a theme</h3>
        <ShareCode skin={shown} onImported={save} />
      </div>

      <div className="themes-preview-pane">
        <LivePreview shellId={preview.shellId} skin={preview.skin} caption={preview.caption} />
      </div>
    </section>
  );
}
