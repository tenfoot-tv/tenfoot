-- Tenfoot's controls over a video in mpv (the owner's mockup, 17 December
-- 2026: the same feel as the music player). mpv draws them over its own
-- picture; the daemon starts mpv with this script, `--osc=no`, and the
-- theme's colours and the folder's name in `--script-opts=tenfoot-...`.
--
-- Hidden: Left and Right go 10 seconds (the line shows a moment), OK pauses,
-- Up, Down and Menu show the controls. Shown: Left and Right move between the
-- buttons, OK presses one, Back hides them; they hide by themselves after a
-- while. Back with nothing shown ends the video. Home is the daemon's.
--
-- Licence: GPL-3.0-or-later, as Tenfoot.

local mp = require "mp"
-- A forced Home can end mpv before shutdown. Keep a recent checkpoint too.
local utils = require "mp.utils"
-- mpv has no function for this file's own path; Lua knows it as "@path".
local script_dir = utils.split_path(debug.getinfo(1, "S").source:sub(2))
local checkpoint = utils.join_path(script_dir, "film-stop.json")
local last_path, last_second, saved_second
local function remember(finished)
    local path = mp.get_property("path") or last_path
    local seconds = mp.get_property_number("time-pos") or last_second
    if not path or not seconds then return end
    local duration = mp.get_property_number("duration")
    if finished or (duration and seconds >= duration - 5) then seconds = 0 end
    last_path, last_second = path, math.floor(seconds)
    if saved_second == last_second then return end
    local file = io.open(checkpoint, "wb")
    if file then
        -- The brackets keep the first answer only: some mpv versions add an empty second one, which write refuses.
        file:write((utils.format_json({path=path, seconds=last_second, date=os.time()})))
        if file:close() then saved_second = last_second end
    end
end
-- Keep the last valid position for end-file, when time-pos has gone away.
mp.observe_property("time-pos", "number", function(_, value)
    if value then
        last_path = mp.get_property("path") or last_path
        last_second = math.floor(value)
    end
end)
mp.add_periodic_timer(5, function() remember(false) end)
mp.register_event("end-file", function(e) remember(e.reason == "eof") end)

local options = require "mp.options"

local o = {
    background = "10131c",
    text = "ffffff",
    muted = "b9c0d0",
    focus = "ffffff",
    folder = "",
    -- Seconds the controls stay with no button.
    hide_after = 5,
    -- Tests only: what is drawn is also written to this file, as subtitles.
    dump = "",
}
options.read_options(o, "tenfoot")

-- RRGGBB to ASS's &HBBGGRR&.
local function ass_colour(hex)
    hex = (hex or "ffffff"):gsub("#", "")
    return "&H" .. hex:sub(5, 6) .. hex:sub(3, 4) .. hex:sub(1, 2) .. "&"
end
local BG, TEXT, MUTED, FOCUS = ass_colour(o.background), ass_colour(o.text), ass_colour(o.muted), ass_colour(o.focus)

-- The page is drawn at 1920 x 1080 and scaled to the window.
local W, H, SIDE = 1920, 1080, 96

local circle_path
local overlay = mp.create_osd_overlay("ass-events")
overlay.res_x, overlay.res_y = W, H

local shown = false
local bar_only = false
local hide_timer = nil
local focus = "play"

-- The buttons, left to right: subtitles and sound at the left, the five in
-- the box, information at the right.
local BUTTONS = { "subs", "audio", "prev", "back10", "play", "fwd10", "next", "info" }

local function index_of(name)
    for i, b in ipairs(BUTTONS) do
        if b == name then
            return i
        end
    end
    return 5
end

local function time_text(seconds)
    if not seconds or seconds < 0 then
        return "0:00"
    end
    seconds = math.floor(seconds)
    local h, m, s = math.floor(seconds / 3600), math.floor(seconds % 3600 / 60), seconds % 60
    if h > 0 then
        return string.format("%d:%02d:%02d", h, m, s)
    end
    return string.format("%d:%02d", m, s)
end

-- Escapes text for ASS.
local function plain(text)
    return (text or ""):gsub("\\", "\\\\"):gsub("{", "\\{"):gsub("}", "\\}"):gsub("\n", " ")
end

-- A filled shape: `alpha` 00 (solid) to FF (clear).
local function shape(colour, alpha, path)
    return "{\\an7\\pos(0,0)\\bord0\\shad0\\1c" .. colour .. "\\1a&H" .. alpha .. "&\\p1}" .. path .. "{\\p0}"
end

-- An outline only: the focus's thin edge.
local function ring(colour, cx, cy, r)
    return "{\\an7\\pos(0,0)\\bord3\\shad0\\3c" .. colour .. "\\1a&HFF&\\3a&H00&\\p1}" .. circle_path(cx, cy, r) .. "{\\p0}"
end

local function rect(x, y, w, h)
    return string.format("m %d %d l %d %d l %d %d l %d %d", x, y, x + w, y, x + w, y + h, x, y + h)
end

-- A rectangle with round corners of radius r (four Bézier corners).
local function round_rect(x, y, w, h, r)
    local k = r * 0.45
    return string.format(
        "m %d %d l %d %d b %d %d %d %d %d %d l %d %d b %d %d %d %d %d %d l %d %d b %d %d %d %d %d %d l %d %d b %d %d %d %d %d %d",
        x + r, y, x + w - r, y, x + w - k, y, x + w, y + k, x + w, y + r,
        x + w, y + h - r, x + w, y + h - k, x + w - k, y + h, x + w - r, y + h,
        x + r, y + h, x + k, y + h, x, y + h - k, x, y + h - r,
        x, y + r, x, y + k, x + k, y, x + r, y)
end

-- A shade from y0 (clear) to y1 (alpha `to`, 00 = solid), in bands.
local function shade(out, y0, y1, from, to)
    local steps = 24
    for i = 0, steps - 1 do
        local a = math.floor(from + (to - from) * (i + 0.5) / steps)
        -- Whole pixels that meet exactly: an overlap would show as a line.
        local ya = math.floor(y0 + (y1 - y0) * i / steps + 0.5)
        local yb = math.floor(y0 + (y1 - y0) * (i + 1) / steps + 0.5)
        out[#out + 1] = shape(BG, string.format("%02X", a), rect(0, math.min(ya, yb), W, math.abs(yb - ya)))
    end
end

local function circle(cx, cy, r)
    return round_rect(cx - r, cy - r, 2 * r, 2 * r, r)
end
circle_path = circle

local function text(x, y, align, size, colour, words, bold)
    return string.format("{\\an%d\\pos(%d,%d)\\fs%d\\bord0\\shad0\\1c%s\\b%d}%s",
        align, x, y, size, colour, bold and 1 or 0, plain(words))
end

-- The icons, drawn in a 48 x 48 box with their middle at (cx, cy).
local function icon(name, cx, cy, colour)
    local function at(points)
        local out = {}
        for _, p in ipairs(points) do
            if type(p) == "string" then
                out[#out + 1] = p
            else
                out[#out + 1] = string.format("%d %d", cx + p[1], cy + p[2])
            end
        end
        return shape(colour, "00", table.concat(out, " "))
    end
    if name == "play" then
        return at({ "m", { -9, -15 }, "l", { 15, 0 }, { -9, 15 } })
    elseif name == "pause" then
        return at({ "m", { -11, -14 }, "l", { -4, -14 }, { -4, 14 }, { -11, 14 },
            "m", { 4, -14 }, "l", { 11, -14 }, { 11, 14 }, { 4, 14 } })
    elseif name == "prev" then
        return at({ "m", { -13, -13 }, "l", { -9, -13 }, { -9, 13 }, { -13, 13 },
            "m", { 13, -13 }, "l", { 13, 13 }, { -7, 0 } })
    elseif name == "next" then
        return at({ "m", { 13, -13 }, "l", { 9, -13 }, { 9, 13 }, { 13, 13 },
            "m", { -13, -13 }, "l", { -13, 13 }, { 7, 0 } })
    elseif name == "back10" then
        return at({ "m", { 1, -12 }, "l", { 1, 12 }, { -13, 0 },
            "m", { 14, -12 }, "l", { 14, 12 }, { 0, 0 } })
    elseif name == "fwd10" then
        return at({ "m", { -1, -12 }, "l", { -1, 12 }, { 13, 0 },
            "m", { -14, -12 }, "l", { -14, 12 }, { 0, 0 } })
    elseif name == "subs" then
        return at({ "m", { -16, -11 }, "l", { 16, -11 }, { 16, 11 }, { -16, 11 },
            "m", { -12, 3 }, "l", { -12, 6 }, { -2, 6 }, { -2, 3 },
            "m", { 2, 3 }, "l", { 2, 6 }, { 12, 6 }, { 12, 3 } })
    elseif name == "audio" then
        return at({ "m", { -14, -5 }, "l", { -7, -5 }, { 3, -14 }, { 3, 14 }, { -7, 5 }, { -14, 5 },
            "m", { 8, -6 }, "l", { 11, -6 }, { 11, 6 }, { 8, 6 } })
    elseif name == "info" then
        return at({ "m", { -2, -4 }, "l", { 3, -4 }, { 3, 13 }, { -2, 13 },
            "m", { -2, -13 }, "l", { 3, -13 }, { 3, -8 }, { -2, -8 } })
    end
    return ""
end

-- What a track is called: its language, else its title, else "Off".
local function track_name(kind)
    local id = mp.get_property(kind == "sub" and "sid" or "aid")
    if not id or id == "no" then
        return "Off"
    end
    for _, t in ipairs(mp.get_property_native("track-list") or {}) do
        if t.type == kind and tostring(t.id) == id then
            if kind == "audio" and t["demux-channel-count"] then
                local n = t["demux-channel-count"]
                local said = n == 6 and "5.1" or n == 8 and "7.1" or n == 2 and "Stereo" or n == 1 and "Mono" or (n .. " ch")
                return (t.lang and t.lang:upper() .. " " or "") .. said
            end
            return t.lang or t.title or ("Track " .. id)
        end
    end
    return "On"
end

local dump

local function draw()
    if not shown and not bar_only then
        overlay.data = ""
        overlay:update()
        dump()
        return
    end
    local out = {}
    local pos = mp.get_property_number("time-pos", 0)
    local length = mp.get_property_number("duration", 0)
    local part = length > 0 and math.min(1, pos / length) or 0
    -- The bar and the times, over the buttons.
    local bar_y = H - 250
    if shown then
        -- A shade that darkens toward the bottom, and one at the top.
        shade(out, H - 640, H, 255, 20)
        shade(out, 220, 0, 255, 70)
        out[#out + 1] = text(SIDE, 64, 7, 24, MUTED, "PLAYING FROM")
        out[#out + 1] = text(SIDE, 96, 7, 44, TEXT, o.folder ~= "" and o.folder or "Videos", true)
        -- The file's name without its ending, when it has no title of its own.
        local title = mp.get_property("media-title", ""):gsub("%.[%w]+$", "")
        out[#out + 1] = text(SIDE, H - 400, 1, 84, TEXT, title, true)
        out[#out + 1] = text(SIDE, H - 340, 1, 34, MUTED, time_text(length))
    else
        shade(out, bar_y - 160, H, 255, 60)
    end
    out[#out + 1] = shape(MUTED, "B0", rect(SIDE, bar_y, W - 2 * SIDE, 6))
    out[#out + 1] = shape(TEXT, "00", rect(SIDE, bar_y, math.floor((W - 2 * SIDE) * part), 6))
    out[#out + 1] = text(SIDE, bar_y + 20, 7, 26, MUTED, time_text(pos))
    out[#out + 1] = text(W - SIDE, bar_y + 20, 9, 26, MUTED, "-" .. time_text(length - pos))
    if shown then
        local row = H - 160
        -- The box in the middle: five buttons of 76, the play button 92.
        local box_w = 4 * 76 + 92 + 4 * 18 + 2 * 22 + 16
        local box_x = (W - box_w) / 2
        out[#out + 1] = shape("&H000000&", "90", round_rect(box_x, row - 56, box_w, 112, 18))
        local x = box_x + 22
        local paused = mp.get_property_bool("pause", false)
        for _, b in ipairs({ "prev", "back10", "play", "fwd10", "next" }) do
            local size = b == "play" and 92 or 76
            local cx = x + size / 2 + (b == "play" and 8 or 0)
            if b == "play" then
                out[#out + 1] = shape(TEXT, "00", circle(cx, row, 46))
                out[#out + 1] = icon(paused and "play" or "pause", cx, row, BG)
            else
                if focus == b then
                    out[#out + 1] = shape(TEXT, "CF", circle(cx, row, 38))
                end
                out[#out + 1] = icon(b, cx, row, TEXT)
            end
            if focus == b then
                -- The focus: a thin edge around the button (Tenfoot's default).
                local r = size / 2 + 6
                out[#out + 1] = ring(FOCUS, cx, row, r)
            end
            x = x + size + 18 + (b == "play" and 16 or 0)
        end
        -- Subtitles and sound at the left, with what they are.
        local left = {
            { "subs", SIDE + 38, track_name("sub") },
            { "audio", SIDE + 38 + 76 + 170, track_name("audio") },
        }
        for _, l in ipairs(left) do
            local name, cx, label = l[1], l[2], l[3]
            if focus == name then
                out[#out + 1] = shape(TEXT, "CF", circle(cx, row, 38))
                out[#out + 1] = ring(FOCUS, cx, row, 42)
            end
            out[#out + 1] = icon(name, cx, row, TEXT)
            out[#out + 1] = text(cx + 48, row, 4, 26, MUTED, label)
        end
        local ix = W - SIDE - 38
        if focus == "info" then
            out[#out + 1] = shape(TEXT, "CF", circle(ix, row, 38))
            out[#out + 1] = ring(FOCUS, ix, row, 42)
        end
        out[#out + 1] = icon("info", ix, row, TEXT)
    end
    overlay.data = table.concat(out, "\n")
    overlay:update()
    dump()
end

-- Tests only: writes what is drawn, with the state, to `o.dump`.
dump = function()
    if o.dump ~= "" then
        local f = io.open(o.dump, "w")
        if f then
            f:write("; focus=" .. focus .. " shown=" .. tostring(shown) .. " bar=" .. tostring(bar_only) .. "\n")
            f:write("[Script Info]\nScriptType: v4.00+\nPlayResX: 1920\nPlayResY: 1080\n\n[V4+ Styles]\n")
            f:write("Format: Name, Fontname, Fontsize, PrimaryColour, BorderStyle, Outline, Shadow, Alignment\n")
            f:write("Style: Default,Segoe UI,40,&H00FFFFFF,1,0,0,7\n\n[Events]\n")
            f:write("Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n")
            for line in overlay.data:gmatch("[^\n]+") do
                f:write("Dialogue: 0,0:00:00.00,9:00:00.00,Default,,0,0,0,," .. line .. "\n")
            end
            f:close()
        end
    end
end

local function hide()
    -- They come back on play, as the music player does.
    shown, bar_only, focus = false, false, "play"
    draw()
end

local function keep_a_while()
    if hide_timer then
        hide_timer:kill()
    end
    hide_timer = mp.add_timeout(o.hide_after, hide)
end

local function show()
    shown, bar_only = true, false
    keep_a_while()
    draw()
end

local function flash_bar()
    if not shown then
        bar_only = true
    end
    keep_a_while()
    draw()
end

local function cycle_track(kind)
    mp.command(kind == "sub" and "cycle sub" or "cycle audio")
end

local function press()
    if focus == "play" then
        mp.command("cycle pause")
    elseif focus == "back10" then
        mp.command("seek -10")
    elseif focus == "fwd10" then
        mp.command("seek 10")
    elseif focus == "prev" then
        mp.command("seek 0 absolute")
    elseif focus == "next" then
        mp.command("playlist-next force")
    elseif focus == "subs" then
        cycle_track("sub")
    elseif focus == "audio" then
        cycle_track("audio")
    elseif focus == "info" then
        -- What the film is: size, kind and length (mpv's own page is not loaded).
        local w, h = mp.get_property_number("width", 0), mp.get_property_number("height", 0)
        local codec = mp.get_property("video-format", "") or ""
        local said = string.format("%d x %d   %s   %s", w, h, codec:upper(), time_text(mp.get_property_number("duration", 0)))
        mp.osd_message(said, 4)
    end
    show()
end

local function move(by)
    local i = math.max(1, math.min(#BUTTONS, index_of(focus) + by))
    focus = BUTTONS[i]
    show()
end

local keys = {
    LEFT = function()
        if shown then move(-1) else mp.command("seek -10"); flash_bar() end
    end,
    RIGHT = function()
        if shown then move(1) else mp.command("seek 10"); flash_bar() end
    end,
    UP = function() show() end,
    DOWN = function() show() end,
    MENU = function() show() end,
    ENTER = function()
        if shown then press() else mp.command("cycle pause"); flash_bar() end
    end,
    BS = function()
        if shown then hide() else mp.command("quit") end
    end,
}
keys.KP_ENTER, keys.SPACE = keys.ENTER, keys.ENTER
keys.ESC, keys.GO_BACK = keys.BS, keys.BS

for key, fn in pairs(keys) do
    mp.add_forced_key_binding(key, "tenfoot-" .. key, fn, { repeatable = key == "LEFT" or key == "RIGHT" })
end

-- The line and the times follow the film while something shows.
mp.add_periodic_timer(1, function()
    if shown or bar_only then
        draw()
    end
end)
mp.observe_property("pause", "bool", function(_, paused)
    if paused then
        show()
    elseif shown or bar_only then
        draw()
    end
end)

-- For the picture test: show the controls with a button focused.
mp.register_script_message("tenfoot-show", function(name)
    focus = name or "play"
    show()
end)

-- The controls show for a moment when the film starts.
mp.register_event("file-loaded", show)
