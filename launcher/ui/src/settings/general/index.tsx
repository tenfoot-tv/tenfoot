// General settings: start-up (feature B), shell mode (feature D), how each app
// fills the screen (feature C), and how the launcher looks and moves. Every
// change goes to the daemon as a message; nothing here starts a program or
// writes a file (CONTRIBUTING.md rule 1).

import { useEffect, useState } from "react";
import { useDisplay, useWeather } from "../../core/data/hooks";
import { link } from "../../core/link";
import type { AppEntry, AutolaunchStatus, CheckItem, FullscreenMode, Place, ShellModeStatus, TemperatureUnit } from "../../core/protocol";
import { loadApps } from "../../core/tauriLink";
import { ChoiceRow, Panel, SettingsButton, Switch, useSettingsItem, type Choice } from "./controls";
import { SHELL_MODE_AFTER_DAYS, TEXT_SIZES, daysOfUse } from "./prefs";
import "./settings.css";

/** The daemon's latest answers about start-up and shell mode, kept while settings is open. */
function useDaemonStatus() {
  const [autolaunch, setAutolaunch] = useState<AutolaunchStatus | null>(null);
  const [shellMode, setShellMode] = useState<ShellModeStatus | null>(null);
  /** When a pending "keep these changes?" runs out (ms since 1970). */
  const [deadline, setDeadline] = useState<number | null>(null);
  const [checks, setChecks] = useState<CheckItem[] | null>(null);
  useEffect(() => {
    const daemon = link();
    const off = daemon.onMessage((m) => {
      if (m.type === "autolaunch") setAutolaunch(m.status);
      if (m.type === "shellMode") {
        setShellMode(m.status);
        setDeadline(m.status.state === "pendingConfirm" ? Date.now() + m.status.secondsLeft * 1000 : null);
      }
      if (m.type === "selfCheck") setChecks(m.items);
    });
    daemon.send({ type: "autolaunch", action: "status" });
    daemon.send({ type: "shellMode", action: "status" });
    return off;
  }, []);
  return { autolaunch, shellMode, deadline, checks };
}

export function GeneralSection() {
  const { autolaunch, shellMode, deadline, checks } = useDaemonStatus();
  const shellPanel = <ShellModePanel status={shellMode} deadline={deadline} checks={checks} />;
  // While "keep these changes?" waits, it comes first, right under Back, where
  // the focus lands when the screen changes.
  const asking = shellMode?.state === "pendingConfirm";
  return (
    <div className="settings-section">
      {asking && shellPanel}
      <StartupPanel status={autolaunch} />
      <DisplayPanel />
      <WeatherPanel />
      <FullscreenPanel />
      {!asking && shellPanel}
    </div>
  );
}

function StartupPanel({ status }: { status: AutolaunchStatus | null }) {
  const enabled = status?.enabled ?? false;
  const signIn =
    status?.autoSignIn === true
      ? "This computer signs in by itself."
      : status?.autoSignIn === false
        ? "This computer still asks for a password when it starts."
        : null;
  return (
    <Panel title="Starting up">
      <Switch
        id="general-autolaunch"
        label="Open the TV screen when the computer starts"
        hint={status ? undefined : "Waiting for the launcher service…"}
        on={enabled}
        onChange={(on) => link().send({ type: "autolaunch", action: on ? "enable" : "disable" })}
      />
      <div className="settings-note">
        <p>
          For the TV screen to appear with no keyboard, Windows must also sign in by itself. Tenfoot does not keep
          your password. The button opens the Windows page where you can turn on automatic sign-in.
        </p>
        {signIn && <p className="settings-strong">{signIn}</p>}
      </div>
      <SettingsButton
        id="general-signin"
        label="Open the Windows sign-in settings"
        onSelect={() => link().send({ type: "autolaunch", action: "openSignInSettings" })}
      />
    </Panel>
  );
}

const UNITS: readonly Choice<TemperatureUnit>[] = [
  { value: "celsius", label: "°C" },
  { value: "fahrenheit", label: "°F" },
];

/** The weather card's place and unit (`weather` requests; places come back as `weatherPlaces`). */
function WeatherPanel() {
  const weather = useWeather();
  const [unit, setUnit] = useState<TemperatureUnit>(weather?.unit === "C" ? "celsius" : "fahrenheit");
  const [name, setName] = useState("");
  const [places, setPlaces] = useState<Place[] | null>(null);
  const [status, setStatus] = useState<string | null>(null);
  const field = useSettingsItem("general-weather-name", () => {});

  useEffect(
    () =>
      link().onMessage((m) => {
        if (m.type === "weatherPlaces") {
          setPlaces(m.places);
          setStatus(m.places.length ? "Choose your place." : "No place with that name was found.");
        }
      }),
    [],
  );

  const search = () => {
    if (!name.trim()) {
      setStatus("Type the name of a town first.");
      return;
    }
    setStatus("Looking…");
    link().send({ type: "weather", action: "search", name: name.trim() });
  };
  const choose = (place: Place) => {
    link().send({ type: "weather", action: "set", place });
    setPlaces(null);
    setStatus(`The weather is now for ${place.name}.`);
  };

  return (
    <Panel title="Weather">
      <p className="settings-hint">{weather ? `Now showing: ${weather.place}` : "No place chosen yet."}</p>
      <ChoiceRow
        id="general-unit"
        label="Temperature"
        choices={UNITS}
        value={unit}
        onChange={(next) => {
          setUnit(next);
          link().send({ type: "weather", action: "unit", unit: next });
        }}
      />
      <label className="settings-choice-label" htmlFor="general-weather-name">
        Town or city
      </label>
      <input
        id="general-weather-name"
        className="settings-input"
        ref={field.ref}
        {...field.props}
        value={name}
        onChange={(e) => setName(e.target.value)}
        autoComplete="off"
        spellCheck={false}
      />
      <SettingsButton id="general-weather-find" label="Find this place" onSelect={search} />
      <output className="settings-hint" aria-live="polite">
        {status ?? ""}
      </output>
      {places?.map((p, i) => (
        <SettingsButton
          key={`${p.name}-${p.latitude}-${p.longitude}`}
          id={`general-weather-place-${i}`}
          label={p.name}
          hint={[p.region, p.country].filter(Boolean).join(", ")}
          onSelect={() => choose(p)}
        />
      ))}
    </Panel>
  );
}

function DisplayPanel() {
  const display = useDisplay();
  // The daemon saves it in config.json and answers with `display`, which App puts on screen.
  const update = (change: { textScale?: number; reduceMotion?: boolean; lite?: boolean }) =>
    link().send({ type: "display", ...change });
  return (
    <Panel title="Screen">
      <ChoiceRow
        id="general-text"
        label="Text size"
        choices={TEXT_SIZES}
        value={display.textScale}
        onChange={(textScale) => update({ textScale })}
      />
      <Switch
        id="general-lite"
        label="Lite mode"
        hint="Simpler pictures and fewer effects. Use it if the screen feels slow."
        on={display.lite}
        onChange={(lite) => {
          update({ lite });
        }}
      />
      <Switch
        id="general-motion"
        label="No movement"
        hint="Nothing slides or grows. The highlight jumps straight to the next item."
        on={display.reduceMotion}
        onChange={(reduceMotion) => update({ reduceMotion })}
      />
    </Panel>
  );
}

const FULLSCREEN_CHOICES: readonly Choice<FullscreenMode>[] = [
  { value: "auto", label: "Automatic" },
  { value: "sendF11", label: "Press F11" },
  { value: "maximiseOnly", label: "Make it big" },
  { value: "off", label: "Leave it alone" },
];

function FullscreenPanel() {
  const [apps, setApps] = useState<AppEntry[] | null>(null);
  useEffect(() => {
    let live = true;
    loadApps()
      .then((list) => live && setApps(list))
      .catch(() => live && setApps([]));
    return () => {
      live = false;
    };
  }, []);

  const choose = (app: AppEntry, fullscreen: FullscreenMode) => {
    const next = { ...app, fullscreen };
    link().send({ type: "saveApp", app: next });
    setApps((list) => list?.map((a) => (a.id === app.id ? next : a)) ?? null);
  };

  return (
    <Panel title="Filling the screen">
      <p className="settings-note">
        How each app fills the TV. Automatic works for most apps. Choose “Leave it alone” for games that set up the
        screen themselves.
      </p>
      {apps === null && <p className="settings-note">Loading your apps…</p>}
      {apps?.length === 0 && <p className="settings-note">No apps have been added yet.</p>}
      {apps?.map((app) => (
        <ChoiceRow
          key={app.id}
          id={`general-fullscreen-${app.id}`}
          label={app.name}
          choices={FULLSCREEN_CHOICES}
          value={app.fullscreen ?? "auto"}
          onChange={(mode) => choose(app, mode)}
        />
      ))}
    </Panel>
  );
}

/** Seconds until `deadline`, counted down on screen; the clock runs only while there is one. */
function useSecondsUntil(deadline: number | null): number | null {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (deadline === null) return;
    const timer = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, [deadline]);
  return deadline === null ? null : Math.max(0, Math.ceil((deadline - now) / 1000));
}

function ShellModePanel({
  status,
  deadline,
  checks,
}: {
  status: ShellModeStatus | null;
  deadline: number | null;
  checks: CheckItem[] | null;
}) {
  const [days] = useState(() => daysOfUse());
  const counted = useSecondsUntil(deadline);
  const off = status === null || status.state === "off";
  const send = (action: "selfCheck" | "enable" | "confirm" | "disable") => link().send({ type: "shellMode", action });

  // Offered after a week of normal use; always shown while it is on, so it can be turned off.
  if (off && days < SHELL_MODE_AFTER_DAYS) {
    return (
      <Panel title="TV-only mode">
        <p className="settings-note">This choice appears after a week of everyday use.</p>
      </Panel>
    );
  }

  if (status?.state === "pendingConfirm") {
    return (
      <Panel title="TV-only mode">
        <output className="settings-strong">
          Keep these changes? If you do nothing, the computer goes back to normal in{" "}
          {Math.min(counted ?? status.secondsLeft, status.secondsLeft)} seconds.
        </output>
        <SettingsButton id="general-shell-keep" label="Keep TV-only mode" onSelect={() => send("confirm")} startHere />
        <SettingsButton id="general-shell-revert" label="Go back to normal" onSelect={() => send("disable")} />
      </Panel>
    );
  }

  if (status?.state === "on") {
    return (
      <Panel title="TV-only mode">
        <p className="settings-note">
          TV-only mode is on: this account shows only the TV screen, not the Windows desktop. To reach Windows, press
          Ctrl+Alt+Delete and open Task Manager.
        </p>
        <SettingsButton id="general-shell-off" label="Turn off TV-only mode" hint="The desktop comes back the next time you sign in." onSelect={() => send("disable")} />
      </Panel>
    );
  }

  const passed = checks !== null && checks.length > 0 && checks.every((c) => c.ok);
  return (
    <Panel title="TV-only mode">
      <p className="settings-note">
        Shows only the TV screen for this account, without the Windows desktop. First, check that this computer is
        ready.
      </p>
      <SettingsButton id="general-shell-check" label="Check this computer" onSelect={() => send("selfCheck")} />
      {checks && (
        <ul className="settings-checks">
          {checks.map((c) => (
            <li key={c.id} className={c.ok ? "settings-check is-ok" : "settings-check"}>
              <span className="settings-check-state">{c.ok ? "Ready" : "Needs attention"}</span>
              <span>
                {c.message}
                {!c.ok && c.howToFix && <span className="settings-hint">{c.howToFix}</span>}
              </span>
            </li>
          ))}
        </ul>
      )}
      {passed && (
        <SettingsButton
          id="general-shell-on"
          label="Turn on TV-only mode"
          hint="You will have 30 seconds to keep or undo the change."
          onSelect={() => send("enable")}
        />
      )}
    </Panel>
  );
}
