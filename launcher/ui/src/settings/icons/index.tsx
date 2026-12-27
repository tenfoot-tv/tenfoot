// Feature A in settings: "Change icon" for a tile, and the tile's colour.
// Remote first: every choice is a big button reached with the arrows; OK
// picks it. Nothing here reads a disk or the network: it asks the daemon
// through ./link.ts (CONTRIBUTING.md rule 1).

import { useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useRows } from "../../core/data/hooks";
import type { Tile } from "../../core/data/types";
import { focusItem, useBackHandler, useFocusable } from "../../core/focus";
import { BUNDLED } from "./bundled";
import { checkColour, ratioText, swatches, type Swatch } from "./contrast";
import {
  DEFAULT_CROP,
  iconsLink,
  type BrowseWant,
  type Crop,
  type IconPick,
  type IconsReply,
  type IconsRequest,
  type TileBackground,
} from "./link";
import "./icons.css";

type View =
  | { name: "tiles" }
  | { name: "menu" }
  | { name: "bundled" }
  | { name: "browse"; want: BrowseWant }
  | { name: "crop"; pick: IconPick; want: BrowseWant }
  | { name: "colour" };

type FolderReply = Extract<IconsReply, { kind: "folder" }>;
type TileReply = Extract<IconsReply, { kind: "tile" }>;
type PreviewReply = Extract<IconsReply, { kind: "preview" }>;

const ZOOM_STEP = 1.25;
const MAX_ZOOM = 4;
const MOVE_STEP = 0.1;

export function IconsSection() {
  const rows = useRows();
  const tiles = useMemo(() => {
    const seen = new Set<string>();
    return rows.flatMap((r) => r.tiles).filter((t) => t.action.kind === "app" && !seen.has(t.id) && seen.add(t.id));
  }, [rows]);

  const [view, setView] = useState<View>({ name: "tiles" });
  const [tileId, setTileId] = useState<string | null>(null);
  const [status, setStatus] = useState<{ text: string; problem: boolean } | null>(null);
  const [described, setDescribed] = useState<TileReply | null>(null);
  const [folder, setFolder] = useState<FolderReply | null>(null);
  const [preview, setPreview] = useState<PreviewReply | null>(null);
  const [crop, setCrop] = useState<Crop>(DEFAULT_CROP);
  const tile = tiles.find((t) => t.id === tileId) ?? null;

  const ask = (request: IconsRequest) => iconsLink().send(request);

  useEffect(
    () =>
      iconsLink().onReply((reply) => {
        switch (reply.kind) {
          case "tile":
            setDescribed(reply);
            return;
          case "folder":
            setFolder(reply);
            return;
          case "preview":
            setPreview(reply);
            return;
          case "done":
            setStatus({ text: reply.message, problem: false });
            if (reply.appId) iconsLink().send({ action: "describe", appId: reply.appId });
            setView((v) => (v.name === "tiles" ? v : { name: "menu" }));
            return;
          case "failed":
            setStatus({ text: reply.message, problem: true });
            setPreview(null);
            return;
        }
      }),
    [],
  );

  const openTile = (t: Tile) => {
    setTileId(t.id);
    setDescribed(null);
    setStatus(null);
    ask({ action: "describe", appId: t.id });
    setView({ name: "menu" });
  };
  const go = (next: View) => {
    setStatus(null);
    setView(next);
  };
  const browse = (want: BrowseWant, path?: string) => {
    setFolder(null);
    ask({ action: "browse", want, path });
    go({ name: "browse", want });
  };
  const showPreview = (pick: IconPick, want: BrowseWant, nextCrop: Crop, fresh: boolean) => {
    if (!tile) return;
    setCrop(nextCrop);
    // A new picture starts blank; a crop change keeps the old preview until the new one arrives.
    if (fresh) setPreview(null);
    ask({ action: "preview", appId: tile.id, pick, crop: nextCrop });
    go({ name: "crop", pick, want });
  };

  // Back goes up one view, the same place as the view's own Back button.
  const parent: View | null =
    !tile || view.name === "tiles"
      ? null
      : view.name === "menu"
        ? { name: "tiles" }
        : view.name === "crop"
          ? { name: "browse", want: view.want }
          : { name: "menu" };
  useBackHandler(() => parent && go(parent), parent !== null);

  if (!tile || view.name === "tiles") {
    return (
      <section className="icons" aria-labelledby="icons-title">
        <h2 id="icons-title" className="icons-title">
          Tile pictures
        </h2>
        <p className="icons-hint">Choose a tile to change its picture or its colour.</p>
        <Status status={status} />
        <div className="icons-grid">
          {tiles.map((t) => (
            <Choice
              key={t.id}
              id={`icons-tile-${t.id}`}
              className="icons-tile-choice"
              takeFocus={t.id === tileId}
              onSelect={() => openTile(t)}
            >
              <TilePicture tile={t} />
              <span className="icons-choice-label">{t.name}</span>
            </Choice>
          ))}
        </div>
      </section>
    );
  }

  const back = (target: View, label = "Back") => (
    <Choice id="icons-back" className="icons-action icons-action-quiet" onSelect={() => go(target)}>
      {label}
    </Choice>
  );

  return (
    <section className="icons" aria-labelledby="icons-title">
      <h2 id="icons-title" className="icons-title">
        {view.name === "colour" ? `Tile colour for ${tile.name}` : `Picture for ${tile.name}`}
      </h2>
      <Status status={status} />

      {view.name === "menu" && (
        <div className="icons-menu">
          <div className="icons-current">
            <TilePicture tile={tile} large />
            <span className="icons-current-name">{tile.name}</span>
          </div>
          <div className="icons-list">
            <Choice id="icons-bundled" className="icons-action" takeFocus onSelect={() => go({ name: "bundled" })}>
              Choose one of our pictures
            </Choice>
            <Choice id="icons-file" className="icons-action" onSelect={() => browse("picture")}>
              Use a photo from a folder or USB stick
            </Choice>
            <Choice id="icons-program" className="icons-action" onSelect={() => browse("program")}>
              Use the picture of a program
            </Choice>
            <Choice id="icons-colour" className="icons-action" onSelect={() => go({ name: "colour" })}>
              Change the tile colour
            </Choice>
            {described?.source === "custom" && (
              <Choice id="icons-reset" className="icons-action" onSelect={() => ask({ action: "reset", appId: tile.id })}>
                Go back to the automatic picture
              </Choice>
            )}
            {back({ name: "tiles" }, "Back to all tiles")}
          </div>
        </div>
      )}

      {view.name === "bundled" && (
        <>
          <p className="icons-hint">Pick a picture. It is saved straight away.</p>
          <div className="icons-grid">
            {BUNDLED.map((icon, i) => (
              <Choice
                key={icon.name}
                id={`icons-bundled-${icon.name}`}
                className="icons-picture-choice"
                takeFocus={i === 0}
                onSelect={() => ask({ action: "set", appId: tile.id, pick: { from: "bundled", name: icon.name }, crop: DEFAULT_CROP })}
              >
                <img className="icons-picture" src={icon.url} alt="" />
                <span className="icons-choice-label">{icon.label}</span>
              </Choice>
            ))}
          </div>
          {back({ name: "menu" })}
        </>
      )}

      {view.name === "browse" && (
        <Browser
          want={view.want}
          folder={folder}
          onOpen={(path) => browse(view.want, path)}
          onPick={(path) => showPreview(view.want === "picture" ? { from: "file", path } : { from: "program", path }, view.want, DEFAULT_CROP, true)}
          back={back({ name: "menu" })}
        />
      )}

      {view.name === "crop" && (
        <CropView
          crop={crop}
          preview={preview}
          onChange={(next) => showPreview(view.pick, view.want, next, false)}
          onUse={() => ask({ action: "set", appId: tile.id, pick: view.pick, crop })}
          back={back({ name: "browse", want: view.want }, "Choose a different one")}
        />
      )}

      {view.name === "colour" && (
        <ColourView
          described={described}
          onPick={(background) => ask({ action: "background", appId: tile.id, background })}
          back={back({ name: "menu" })}
        />
      )}
    </section>
  );
}

/** A focusable button. `takeFocus` moves the focus to it when it appears. */
function Choice({
  id,
  className,
  takeFocus = false,
  pressed,
  onSelect,
  onFocused,
  children,
}: {
  id: string;
  className: string;
  takeFocus?: boolean;
  pressed?: boolean;
  onSelect: () => void;
  /** Called each time the focus arrives here. */
  onFocused?: () => void;
  children: ReactNode;
}) {
  const f = useFocusable(id, onSelect);
  const el = useRef<HTMLButtonElement | null>(null);
  const latest = useRef(onFocused);
  useLayoutEffect(() => {
    latest.current = onFocused;
  });
  // A new view takes the focus to its first choice.
  useLayoutEffect(() => {
    if (takeFocus) focusItem(id);
  }, [takeFocus, id]);
  useEffect(() => {
    if (!f.focused) return;
    el.current?.scrollIntoView({ block: "nearest", inline: "nearest" });
    latest.current?.();
  }, [f.focused]);
  return (
    <button
      type="button"
      className={className}
      aria-pressed={pressed}
      ref={(node) => {
        el.current = node;
        f.ref(node);
      }}
      {...f.props}
    >
      {children}
    </button>
  );
}

function Status({ status }: { status: { text: string; problem: boolean } | null }) {
  return (
    <output className={status?.problem ? "icons-status icons-status-problem" : "icons-status"} aria-live="polite">
      {status?.text ?? ""}
    </output>
  );
}

/** A tile as the home screen draws it: its picture on its colour. */
function TilePicture({ tile, large = false }: { tile: Tile; large?: boolean }) {
  const icon = tile.icon;
  return (
    <span
      className={large ? "icons-tile icons-tile-large" : "icons-tile"}
      style={{ background: tile.background, color: tile.foreground }}
      aria-hidden="true"
    >
      {icon.kind === "image" ? (
        <img className="icons-tile-image" src={icon.url} alt="" />
      ) : (
        <span className="icons-tile-letters">{icon.kind === "monogram" ? icon.letters : tile.name.slice(0, 1)}</span>
      )}
    </span>
  );
}

const KIND_WORDS: Record<string, string> = {
  drive: "Drive",
  usb: "USB stick",
  folder: "Folder",
  picture: "Picture",
  program: "Program",
};

function Browser({
  want,
  folder,
  onOpen,
  onPick,
  back,
}: {
  want: BrowseWant;
  folder: FolderReply | null;
  onOpen: (path?: string) => void;
  onPick: (path: string) => void;
  back: ReactNode;
}) {
  if (!folder) {
    return (
      <>
        <p className="icons-hint">Looking…</p>
        {back}
      </>
    );
  }
  const where = folder.path ?? (want === "picture" ? "Where is the photo?" : "Where is the program?");
  return (
    <>
      <p className="icons-hint">
        {folder.path ? `Looking in: ${where}` : where}
      </p>
      <p className="icons-hint">
        {want === "picture" ? "Only photos and pictures are shown." : "Only programs are shown."}
      </p>
      <div className="icons-list">
        {folder.parent !== null && (
          <Choice id="icons-up" className="icons-row" takeFocus onSelect={() => onOpen(folder.parent || undefined)}>
            <span className="icons-row-kind" />
            <span className="icons-row-name">Up one folder</span>
          </Choice>
        )}
        {folder.entries.map((entry, i) => (
          <Choice
            key={entry.path}
            id={`icons-entry-${entry.path}`}
            className="icons-row"
            takeFocus={folder.parent === null && i === 0}
            onSelect={() => (entry.kind === "picture" || entry.kind === "program" ? onPick(entry.path) : onOpen(entry.path))}
          >
            <span className="icons-row-kind">{KIND_WORDS[entry.kind]}</span>
            <span className="icons-row-name">{entry.name}</span>
          </Choice>
        ))}
        {folder.entries.length === 0 && (
          <p className="icons-hint">{want === "picture" ? "No pictures in this folder." : "No programs in this folder."}</p>
        )}
        {folder.more && <p className="icons-hint">This folder is very full; only the first 400 are shown.</p>}
        {back}
      </div>
    </>
  );
}

function CropView({
  crop,
  preview,
  onChange,
  onUse,
  back,
}: {
  crop: Crop;
  preview: PreviewReply | null;
  onChange: (crop: Crop) => void;
  onUse: () => void;
  back: ReactNode;
}) {
  const clamp = (v: number) => Math.min(1, Math.max(0, v));
  const move = (dx: number, dy: number) =>
    onChange({ ...crop, centerX: clamp(crop.centerX + dx), centerY: clamp(crop.centerY + dy) });
  const canMove = crop.mode === "fill" || crop.zoom > 1;
  return (
    <div className="icons-menu">
      <div className="icons-current">
        <span
          className="icons-tile icons-tile-large"
          style={preview ? { background: preview.colors.background, color: preview.colors.foreground } : undefined}
          aria-hidden="true"
        >
          {preview ? <img className="icons-tile-image" src={preview.image} alt="" /> : <span className="icons-tile-letters">…</span>}
        </span>
        <span className="icons-current-name">{preview ? "This is how the tile will look." : "Getting the picture ready…"}</span>
      </div>
      <div className="icons-list">
        <div className="icons-pair">
          <Choice id="icons-fit" className="icons-action" pressed={crop.mode === "fit"} onSelect={() => onChange({ ...crop, mode: "fit" })}>
            {crop.mode === "fit" ? "Showing the whole picture" : "Show the whole picture"}
          </Choice>
          <Choice id="icons-fill" className="icons-action" pressed={crop.mode === "fill"} onSelect={() => onChange({ ...crop, mode: "fill" })}>
            {crop.mode === "fill" ? "Filling the whole tile" : "Fill the whole tile"}
          </Choice>
        </div>
        <div className="icons-pair">
          <Choice id="icons-bigger" className="icons-action" onSelect={() => onChange({ ...crop, zoom: Math.min(MAX_ZOOM, crop.zoom * ZOOM_STEP) })}>
            Make bigger
          </Choice>
          <Choice id="icons-smaller" className="icons-action" onSelect={() => onChange({ ...crop, zoom: Math.max(1, crop.zoom / ZOOM_STEP) })}>
            Make smaller
          </Choice>
        </div>
        {canMove && (
          <div className="icons-pair">
            <Choice id="icons-left" className="icons-action" onSelect={() => move(-MOVE_STEP, 0)}>
              Show more of the left
            </Choice>
            <Choice id="icons-right" className="icons-action" onSelect={() => move(MOVE_STEP, 0)}>
              Show more of the right
            </Choice>
            <Choice id="icons-up-part" className="icons-action" onSelect={() => move(0, -MOVE_STEP)}>
              Show more of the top
            </Choice>
            <Choice id="icons-down-part" className="icons-action" onSelect={() => move(0, MOVE_STEP)}>
              Show more of the bottom
            </Choice>
          </div>
        )}
        <Choice id="icons-use" className="icons-action icons-action-main" takeFocus onSelect={onUse}>
          Use this picture
        </Choice>
        {back}
      </div>
    </div>
  );
}

function ColourView({
  described,
  onPick,
  back,
}: {
  described: TileReply | null;
  onPick: (background: TileBackground) => void;
  back: ReactNode;
}) {
  const options = useMemo(() => swatches(), []);
  const auto: Swatch | null = described ? checkColour(described.autoColors.background) : null;
  const chosen = described?.background;
  const [looking, setLooking] = useState<Swatch | null>(null);
  const shown = looking ?? auto;
  return (
    <>
      <p className="icons-hint">
        The words on a tile must be easy to read from the sofa. Each colour says whether they are.
      </p>
      <p className={shown && !shown.readable ? "icons-check icons-check-problem" : "icons-check"} aria-live="polite">
        {shown
          ? `${shown.readable ? "Easy to read" : "Hard to read: choose another colour"} (contrast ${ratioText(shown.ratio)})`
          : ""}
      </p>
      <div className="icons-grid">
        <Choice
          id="icons-colour-auto"
          className="icons-colour-choice"
          takeFocus
          pressed={chosen?.mode === "auto"}
          onSelect={() => onPick({ mode: "auto" })}
          onFocused={() => setLooking(auto)}
        >
          <SwatchBox swatch={auto} />
          <span className="icons-choice-label">Automatic</span>
          <span className="icons-choice-note">{chosen?.mode === "auto" ? "Chosen" : "From the picture"}</span>
        </Choice>
        {options.map((s) => (
          <Choice
            key={s.token}
            id={`icons-colour-${s.token}`}
            className="icons-colour-choice"
            pressed={chosen?.mode === "color" && chosen.color === s.background}
            onSelect={() => onPick({ mode: "color", color: s.background })}
            onFocused={() => setLooking(s)}
          >
            <SwatchBox swatch={s} />
            <span className="icons-choice-label">{s.readable ? "Easy to read" : "Hard to read"}</span>
            <span className="icons-choice-note">
              {chosen?.mode === "color" && chosen.color === s.background ? "Chosen" : ratioText(s.ratio)}
            </span>
          </Choice>
        ))}
      </div>
      {back}
    </>
  );
}

/** A sample tile in one colour, with sample words in its label colour. */
function SwatchBox({ swatch }: { swatch: Swatch | null }) {
  return (
    <span
      className="icons-swatch"
      style={swatch ? { background: swatch.background, color: swatch.foreground } : undefined}
      aria-hidden="true"
    >
      Aa
    </span>
  );
}
