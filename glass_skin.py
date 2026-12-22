"""Flight systems dashboard. All pages share one telemetry client."""

import os
import tkinter as tk
import customtkinter as ctk
from PIL import Image, ImageDraw
from tkinter import font as tkfont

BG, BAR, CARD, EDGE = "#080f17", "#101a25", "#121f2d", "#263b4c"
INK, DIM, CYAN, SELECT = "#edf5ff", "#a2b8cb", "#63f5ec", "#14373f"


def panel(parent, color=None, side="top", fill="x", expand=False, pad=0, gap=0):
    f = tk.Frame(parent, bg=color or parent["bg"], padx=pad, pady=pad)
    f.pack(side=side, fill=fill, expand=expand, pady=gap)
    return f


def label(parent, text, size=14, color=INK, side="top", bold=False, mono=False, **kw):
    l = tk.Label(
        parent,
        text=text,
        bg=parent["bg"],
        fg=color,
        anchor="w",
        font=("Consolas" if mono else "Segoe UI", -size, "bold" if bold else "normal"),
        **kw,
    )
    l.pack(side=side, fill="x" if side == "top" else "none")
    return l


SURFACE = "#1a2e40"
HOVER = "#25485e"
ACCENT = "#24505a"
TYPE = ("Segoe UI", 14, "bold")


def nav_icon(name, color):
    """Render the sidebar symbols at 4x to keep diagonal strokes smooth."""
    image = Image.new("RGBA", (80, 80))
    pen = ImageDraw.Draw(image)

    def line(*points):
        pen.line(points, fill=color, width=6, joint="curve")

    def circle(radius):
        pen.ellipse(
            (40 - radius, 40 - radius, 40 + radius, 40 + radius), outline=color, width=6
        )

    if name == "Overview":
        for x in (6, 45):
            for y in (6, 45):
                pen.rounded_rectangle((x, y, x + 28, y + 28), 5, outline=color, width=5)
    elif name == "RWR setup":
        circle(34)
        circle(18)
        line((40, 40), (67, 13))
    elif name == "Capacitor":
        line((47, 4), (13, 46), (35, 46), (31, 76), (67, 32), (44, 32), (47, 4))
    elif name == "HUD layout":
        for x, dx in ((8, 20), (72, -20)):
            for y, dy in ((12, 16), (68, -16)):
                line((x + dx, y), (x, y), (x, y + dy))
        circle(9)
    elif name == "Hotkeys":
        pen.rounded_rectangle((4, 15, 76, 65), 8, outline=color, width=5)
        for x in range(16, 69, 12):
            for y in (28, 39):
                pen.rectangle((x - 2, y - 2, x + 2, y + 2), fill=color)
        line((23, 53), (57, 53))
    elif name == "Telemetry":
        line((3, 41), (20, 41), (31, 12), (46, 68), (57, 31), (66, 41), (77, 41))
    else:
        for x, y in ((26, 16), (54, 40), (33, 64)):
            line((6, y), (x - 9, y))
            line((x + 9, y), (74, y))
            pen.ellipse((x - 9, y - 9, x + 9, y + 9), outline=color, width=5)
    return ctk.CTkImage(light_image=image, size=(19, 19))


class Button(ctk.CTkButton):
    def set_disabled(self, disabled):
        self.configure(state="disabled" if disabled else "normal")

    def set_text(self, text):
        self.configure(text=text)

    def set_colors(self, bg=None, fg=None):
        self.configure(
            fg_color=bg,
            text_color=fg,
            hover_color=HOVER if fg != "#04211f" else "#95fff7",
        )


def button(parent, text, cmd, side="left", color=INK, **kw):
    icon = len(text) == 1
    nav = "anchor" in kw
    width = kw.pop("width", None)
    if width is None:
        width = (
            34
            if icon
            else tkfont.Font(
                root=parent, family="Segoe UI", size=-14, weight="bold"
            ).measure(text)
            + 30
        )
    b = Button(
        parent,
        text=text,
        command=cmd,
        width=width,
        height=42 if nav else 34,
        corner_radius=10 if nav else 9,
        border_spacing=12 if nav else 2,
        border_width=0 if nav else 1,
        border_color=ACCENT if color == CYAN else "#30485c",
        fg_color=SELECT if color == CYAN else SURFACE,
        hover_color=HOVER,
        text_color=color,
        text_color_disabled="#728598",
        font=TYPE,
        **kw,
    )
    b.pack(side=side, fill="x" if side == "top" else "none", padx=3, pady=3)
    return b


def shell(parent, color=CARD, radius=16):
    # Inset the Tk content so its background never covers the curved edges.
    border = ctk.CTkFrame(
        parent,
        fg_color=color,
        border_color=EDGE,
        border_width=1,
        corner_radius=radius,
        width=1,
        height=1,
    )
    content = tk.Frame(border, bg=color)
    content.pack(fill="both", expand=True, padx=18, pady=14)
    return border, content


def card(parent, title):
    border, box = shell(parent)
    border.pack(fill="x", pady=6)
    label(box, title, 18, bold=True)
    return box


class Dashboard:
    def __init__(self, app, module):
        self.app, self.root, self.r = app, app.root, app.rwr
        root = self.root
        self.drag = self.resize = self.native_frame = None
        self.maximized = False
        # Keep the same physical coordinates as the Tk HUD and capture regions.
        ctk.deactivate_automatic_dpi_awareness()
        ctk.set_appearance_mode("dark")
        root.configure(bg=BG)
        root.minsize(990, 650)
        root.geometry(
            f"{min(1220,root.winfo_screenwidth()-30)}x{min(790,root.winfo_screenheight()-72)}+12+12"
        )
        if os.name == "nt":
            from desktop_window import ManagedWindowFrame

            self.native_frame = ManagedWindowFrame(root)
            root.bind("<Map>", self.mapped, add="+")
            root.bind("<Configure>", self.configure_frame, add="+")
        self.background = bar = panel(root, BAR, pad=8)
        brand = label(
            bar, "  ◬   RWR-X    /    ADVANCED COMBAT WARNING SYSTEM", 15, CYAN, "left", True, True
        )
        if self.native_frame:
            for title, command in (
                ("×", app.on_close),
                ("□", self.maximize),
                ("—", self.minimize),
            ):
                button(bar, title, command, "right").configure(
                    fg_color=BAR,
                    border_width=0,
                    hover_color="#973e50" if title == "×" else HOVER,
                )
        app.feed_readout = label(
            bar, "OPEN TELEMETRY TO CONNECT", 13, CYAN, "right", mono=True
        )
        for widget in (bar, brand, app.feed_readout):
            widget.bind("<ButtonPress-1>", self.press)
            widget.bind("<B1-Motion>", self.drag_motion)
            widget.bind("<ButtonRelease-1>", self.release)
            widget.bind("<Double-Button-1>", lambda e: self.maximize())
        foot = panel(root, BAR, side="bottom", pad=5)
        label(
            foot,
            "  RWR-X    /    v" + module.__version__.removesuffix(".0"),
            12,
            DIM,
            "left",
            mono=True,
        )
        grip = label(foot, " ◢ ", 15, DIM, "right", cursor="sizing")
        grip.bind("<ButtonPress-1>", self.begin_resize)
        grip.bind("<B1-Motion>", self.drag_motion)
        grip.bind("<ButtonRelease-1>", self.release)
        app.update_status_label = label(foot, "", 12, CYAN, "right")
        self.nav = panel(root, "#0c151f", "left", "y", pad=12)
        self.body = panel(root, BG, fill="both", expand=True, pad=18)
        self.body.configure(pady=10)
        self.pages = {}
        self.links = {}
        self.icons = {}
        self.r.load_controls()
        for group, items in (
            ("FLIGHT", ("Overview", "RWR setup", "Capacitor", "HUD layout")),
            ("APP", ("Hotkeys", "Telemetry", "Settings")),
        ):
            label(self.nav, group, 12, DIM, mono=True, pady=14)
            for name in items:
                self.icons[name] = (nav_icon(name, DIM), nav_icon(name, CYAN))
                self.links[name] = button(
                    self.nav,
                    "CAP OCR · EXP" if name == "Capacitor" else name,
                    lambda n=name: self.show(n),
                    "top",
                    width=164,
                    image=self.icons[name][0],
                    anchor="w",
                )
                page = self.pages[name] = tk.Frame(self.body, bg=BG)
                label(
                    page,
                    "Radar warning receiver" if name == "RWR setup" else name,
                    27,
                    bold=True,
                )
        self.receiver()
        self.telemetry()
        self.flight(module)
        self.show("RWR setup")
        root.after(30, self.r.tick)
        root.update_idletasks()
        if self.native_frame:
            self.native_frame.attach()
            root.deiconify()

    def show(self, name):
        for key, page in self.pages.items():
            page.pack_forget()
            self.links[key].configure(
                image=self.icons[key][key == name],
                border_width=1 if key == name else 0,
                border_color=ACCENT,
            )
            self.links[key].set_colors(
                SELECT if key == name else self.nav["bg"], CYAN if key == name else DIM
            )
        self.pages[name].pack(fill="both", expand=True)
        self.active = name

    def mapping(self, parent, key):
        r = self.r
        names = {
            "Lock": "Slow tone",
            "Inbound": "Fast + FLARE",
            "Advisory": "Fast tone",
            "Silent": "Silent",
        }
        var = r.values[key]

        actions = {title: value for value, title in names.items()}

        def select(title):
            var.set(actions[title])
            r.save()

        control = ctk.CTkOptionMenu(
            parent,
            values=list(actions),
            command=select,
            width=150,
            height=34,
            corner_radius=9,
            dynamic_resizing=False,
            font=("Segoe UI", 14),
            dropdown_font=("Segoe UI", 14),
            fg_color=SURFACE,
            button_color=EDGE,
            button_hover_color=HOVER,
            text_color=INK,
            dropdown_fg_color=BAR,
            dropdown_text_color=INK,
            dropdown_hover_color=ACCENT,
        )
        control.set(names[var.get()])
        control.pack(side="right")

    def receiver(self):
        r = self.r
        page = self.pages["RWR setup"]
        line = panel(page, gap=4)
        self.app.misl_readout = label(
            line, "MISL    OFFLINE", 14, CYAN, "right", True, True
        )
        label(
            line,
            "Choose how each missile warning sounds and what appears on your HUD.",
            14,
            DIM,
            "left",
        )
        row = panel(page, gap=5)
        row.columnconfigure(0, weight=3, uniform="pair")
        row.columnconfigure(1, weight=2, uniform="pair")
        boxes = []
        for i in range(2):
            border, box = shell(row)
            border.grid(row=0, column=i, sticky="nsew", padx=(0, 14) if not i else 0)
            boxes.append(box)
        tones, hud = boxes
        line = panel(tones)
        label(line, "Warning tones", 18, INK, "left", True)
        button(line, "Stop test", lambda: r.test("Silent"), "right", CYAN)
        for key, title in (("Major steady", "Missile Lock"), ("Major flashing", "Missile Inbound")):
            line = panel(tones, gap=2)
            play = button(
                line, "▶", lambda k=key: r.test(r.values[k].get()), color=CYAN
            )
            if key == "Major flashing":
                play.configure(
                    fg_color="#3a242e",
                    border_color="#6d3848",
                    text_color="#ff8798",
                    hover_color="#613244",
                )
            label(line, "  " + title, 15, INK, "left", True)
            self.mapping(line, key)
        line = panel(tones, gap=3)
        label(line, "VOLUME  ", 12, DIM, "left", mono=True)
        percent = label(
            line, str(r.vol.get()) + "%", 14, CYAN, "right", mono=True, width=5
        )

        def volume_changed(value):
            percent.configure(text=f"{round(value)}%")
            if getattr(self, "volume_job", None):
                self.root.after_cancel(self.volume_job)
            self.volume_job = self.root.after(200, self.save_volume)

        scale = ctk.CTkSlider(
            line,
            from_=0,
            to=100,
            number_of_steps=100,
            variable=r.vol,
            width=120,
            height=18,
            fg_color=EDGE,
            progress_color=CYAN,
            button_color="#b7fff8",
            button_hover_color=INK,
            command=volume_changed,
        )
        scale.pack(side="left", fill="x", expand=True, padx=6)
        scale.bind("<ButtonRelease-1>", self.save_volume)
        label(hud, "HUD preview", 18, bold=True)
        rim = ctk.CTkFrame(
            hud, fg_color=BG, corner_radius=11, border_width=1, border_color=EDGE
        )
        rim.pack(fill="x", pady=5)
        screen = tk.Canvas(
            rim,
            bg=BG,
            width=100,
            height=76,
            highlightthickness=0,
            highlightbackground=EDGE,
        )
        screen.pack(fill="x", padx=7, pady=7)

        def draw(event):
            screen.delete("all")
            for x in range(0, event.width, 24):
                screen.create_line(x, 0, x, event.height, fill="#112233")
            for y in range(0, event.height, 24):
                screen.create_line(0, y, event.width, y, fill="#112233")
            screen.create_text(
                event.width / 2,
                event.height / 2,
                tags="warning",
                font=("Segoe UI", -23, "bold"),
            )
            self.paint_preview()

        self.screen = screen
        self.preview_index = 0
        screen.bind("<Configure>", draw)
        button(hud, "Cycle warnings   →", self.cycle, "top")
        label(hud, "Preview only   /   No audio", 13, DIM)
        border, cm = shell(page)
        border.pack(fill="x", pady=6)
        line = panel(cm)
        label(line, "Alert thresholds", 18, INK, "left", True)
        boost = r.values["Boost low"]
        label(line, "  Boost Low (%) ", 14, INK, "left", True)
        button(line, "−", lambda: self.step(boost, -1, 50, 25), "left", CYAN)
        label(line, "", 15, INK, "left", mono=True, textvariable=boost, width=2)
        button(line, "+", lambda: self.step(boost, 1, 50, 25), "left", CYAN)
        line = panel(cm)
        self.switch = ctk.CTkSwitch(
            line,
            text="HUD warnings",
            font=TYPE,
            text_color=INK,
            fg_color="#3b5266",
            progress_color="#19a79f",
            button_color=INK,
            button_hover_color=CYAN,
            switch_width=42,
            switch_height=22,
            command=r.toggle_hud,
        )
        self.switch.pack(side="right", pady=5, padx=4)
        if r.hud_enabled:
            self.switch.select()
        # Share the HUD switch row so the footer fits at 990 x 650.
        shield = r.values["Shield critical"]
        label(line, "Shield critical (%)  ", 14, INK, "left", True)
        button(line, "−", lambda: self.step(shield, -1, 99), "left", CYAN)
        self.shield_level = label(
            line, "", 15, INK, "left", mono=True, textvariable=shield, width=3
        )
        button(line, "+", lambda: self.step(shield, 1, 99), "left", CYAN)
        altitude = r.values["Altitude"]
        label(line, "  AGL (m) ", 14, INK, "left", True)
        entry = tk.Entry(line, width=5, justify="center", bg=SURFACE, fg=INK,
                         insertbackground=INK, relief="flat", font=("Consolas", -15))

        def display_altitude(*_):
            entry.delete(0, "end")
            entry.insert(0, altitude.get())

        def commit_altitude(event):
            value = entry.get().strip()
            if value.isdecimal() and len(value) <= 5:
                altitude.set(str(min(5000, (int(value) + 12) // 25 * 25)))
                r.save()
            display_altitude()

        def adjust_altitude(delta):
            self.step(altitude, delta, 5000)
            display_altitude()

        button(line, "−", lambda: adjust_altitude(-25), "left", CYAN)
        entry.pack(side="left")
        display_altitude()
        entry.bind("<Return>", commit_altitude)
        entry.bind("<FocusOut>", commit_altitude)
        entry.bind("<Escape>", display_altitude)
        button(line, "+", lambda: adjust_altitude(25), "left", CYAN)
        button(line, "▶", lambda: r.play_altitude(preview=True), "left")
        label(line, " 0 = Off", 13, DIM, "left")
        r.counts = {}
        columns = panel(cm)
        for key in ("FLARE", "NOISE"):
            if key == "NOISE":
                tk.Frame(columns, bg=EDGE, width=1).pack(side="left", fill="y", padx=14)
            col = panel(columns, side="left", fill="both", expand=True)
            r.counts[key] = label(
                col, key + "  —", 16, INK, "left", True, True, width=14
            )
            var = r.values[key.title() + " low"]
            button(col, "+", lambda v=var: self.step(v, 1), "right", CYAN)
            label(col, "", 15, INK, "right", mono=True, textvariable=var, width=3)
            button(col, "−", lambda v=var: self.step(v, -1), "right", CYAN)
            label(col, "Low at", 13, DIM, "right")
        line = panel(page)
        button(line, "Telemetry   →", r.open, "right", CYAN)
        button(line, "Import tones", r.import_tones, "right")
        r.source = label(
            line,
            "Tone source: "
            + (
                "Pack installed"
                if (r.folder / "RWR-Tones.zip").exists()
                else "Built-in RWR"
            ),
            13,
            DIM,
            "left",
        )
        self.feedback = tk.StringVar(
            self.root, value="Open Telemetry to connect or preview tones offline."
        )
        self.message = label(page, "", 13, CYAN, textvariable=self.feedback)

    def paint_preview(self):
        name = ("FLARE LOW", "FLARE OUT", "NOISE LOW", "NOISE OUT", "FLARE")[
            self.preview_index
        ]
        self.screen.itemconfigure(
            "warning", text=name, fill="#ffb238" if name.endswith("LOW") else "#ff5858"
        )

    def cycle(self):
        self.preview_index = (self.preview_index + 1) % 5
        self.paint_preview()

    def step(self, var, amount, maximum=100, minimum=0):
        var.set(str(max(minimum, min(maximum, int(var.get()) + amount))))
        self.r.save()

    def save_volume(self, event=None):
        if getattr(self, "volume_job", None):
            self.root.after_cancel(self.volume_job)
            self.volume_job = None
        self.r.save()

    def telemetry(self):
        page = self.pages["Telemetry"]
        r = self.r
        box = card(page, "Local connection    /    127.0.0.1:2942")
        line = panel(box, gap=8)
        label(line, "Passphrase    ", 14, DIM, "left")
        r.key = ctk.CTkEntry(
            line,
            show="*",
            fg_color=BG,
            text_color=INK,
            border_color="#365069",
            border_width=1,
            corner_radius=10,
            height=38,
            font=("Consolas", 16),
        )
        r.key.pack(side="left", fill="x", expand=True, padx=6)
        r.key.bind("<Return>", lambda e: r.toggle() if not r.stream else None)
        r.connect = button(line, "Connect", r.toggle, color=CYAN, width=112)
        button(line, "Forget key", r.forget)
        r.key_status = label(
            box, "Valid keys are saved for this Windows user.", 14, DIM
        )
        r.status = label(box, "Offline", 15, CYAN, mono=True, pady=6)
        r.note = self.feedback
        label(box, "", 14, INK, textvariable=self.feedback)
        box = card(page, "Stream history")
        r.log = tk.Listbox(
            box,
            height=9,
            width=40,
            font=("Consolas", -13),
            bg=BG,
            fg=DIM,
            bd=0,
            highlightthickness=0,
        )
        r.log.pack(fill="x", pady=10)
        button(box, "Open data folder", r.folder_open)
        button(box, "RWR setup", lambda: self.show("RWR setup"), "right", CYAN)

    def flight(self, module):
        a = self.app
        box = card(self.pages["Overview"], "Countermeasure inventory")
        a.cm_readout = label(
            box, "FLARE   —       NOISE   —", 24, CYAN, mono=True, pady=16
        )
        button(box, "RWR setup", lambda: self.show("RWR setup"), color=CYAN)
        button(box, "Telemetry", self.r.open)
        box = card(self.pages["Overview"], "Capacitor OCR   /   Experimental")
        line = panel(box, gap=12)
        a.status_dot = label(line, "●  ", 17, CYAN, "left")
        a.status_label = label(line, "Ready", 17, CYAN, "left", True)
        button(box, "Capacitor", lambda: self.show("Capacitor"))
        box = card(self.pages["Capacitor"], "Weapon capacitor OCR   /   EXPERIMENTAL")
        label(box, "Optional. Readings vary by ship, HUD layout, lighting and resolution.", 13, DIM)
        a.ring = module.RingGauge(box)
        a.ring.pack(pady=10)
        line = panel(box)
        label(line, "Warning threshold   ", 15, DIM, "left")
        a.threshold_label = label(line, "--", 18, CYAN, "left", True)
        a.toggle_btn = button(line, "Start CAP OCR", a.toggle_monitoring, "right", CYAN)
        a.calibrate_btn = button(line, "Calibrate", a.do_calibrate, "right")
        box = card(self.pages["HUD layout"], "Capacitor position")
        a.position_label = label(box, "Center Low", 17, CYAN, pady=8)
        a.position_buttons = {}
        for pos in ("high", "left", "center", "right", "low"):
            key = "center" if pos == "center" else "center-" + pos
            a.position_buttons[key] = button(
                box, pos.title(), lambda k=key: a.set_overlay_position(k)
            )
        box = card(self.pages["HUD layout"], "Test on screen")
        label(box, "Manual tests work offline and ignore ship power.", 14, DIM, pady=8)
        a.test_flare_btn = button(box, "FLARE", a.test_flare)
        for name in ("FLARE LOW", "FLARE OUT", "NOISE LOW", "NOISE OUT"):
            button(box, name, lambda n=name: self.r.notify([n]))
        box = card(self.pages["Hotkeys"], "Global shortcuts")
        a.hotkey_label = label(
            box, "", 15, DIM, wraplength=680, justify="left", pady=14
        )
        a.hotkey_edit_btn = button(
            box, "Edit hotkeys", a.open_hotkey_settings, color=CYAN
        )
        radar = card(self.pages["Settings"], "Radar Lock and Pull Up")
        radar_line = panel(radar)
        enabled = tk.BooleanVar(self.root, value=self.r.radar_enabled)
        switch = ctk.CTkSwitch(
            radar_line, text="Radar chirp", variable=enabled,
            command=lambda: self.r.set_radar(enabled.get()),
        )
        switch.pack(side="left")
        button(radar_line, "Preview", self.r.chirp, "right")
        line = panel(radar)
        label(line, "Pull Up  ", 14, INK, "left", True)
        button(line, "▶", lambda: self.r.play_altitude(preview=True, pull_up=True), "left")
        label(line, "Time until Impact Warning (s)", 13, DIM, "left")
        seconds = self.r.values["Pull Up"]
        button(line, "−", lambda: self.step(seconds, -1, 10), "left", CYAN)
        label(line, "", 14, INK, "left", textvariable=seconds, width=2)
        button(line, "+", lambda: self.step(seconds, 1, 10), "left", CYAN)
        label(line, " 0 = Off  ·  Gear up only", 13, DIM, "left")
        box = card(self.pages["Settings"], "Application")
        button(box, "Updates", lambda: a.updater.open_settings())
        button(box, "Open data folder", self.r.folder_open)
        button(box, "Reset to defaults", a.reset_to_defaults, "right", "#ff8787")

    def mapped(self, event):
        if event.widget == self.root:
            self.native_frame.attach()
            self.configure_frame(event)

    def configure_frame(self, event=None):
        if self.native_frame and (event is None or event.widget == self.root):
            self.native_frame.update_corners(self.maximized)

    def begin_resize(self, e):
        self.resize = (
            e.x_root,
            e.y_root,
            self.root.winfo_width(),
            self.root.winfo_height(),
        )

    def press(self, e):
        left, top = (
            self.native_frame.position()
            if self.native_frame
            else (self.root.winfo_x(), self.root.winfo_y())
        )
        self.drag = (e.x_root - left, e.y_root - top)

    def release(self, e):
        self.drag = self.resize = None

    def drag_motion(self, event):
        if self.resize:
            x, y, w, h = self.resize
            width = max(990, w + event.x_root - x)
            height = max(650, h + event.y_root - y)
            self.root.geometry(f"{width}x{height}")
        elif self.drag and not self.maximized:
            x, y = event.x_root - self.drag[0], event.y_root - self.drag[1]
            if self.native_frame is not None:
                self.native_frame.move(x, y)
            else:
                self.root.geometry(f"{x:+d}{y:+d}")

    def minimize(self):
        # Windows keeps the same managed HWND and taskbar entry while iconic.
        if self.native_frame is None:
            self.root.overrideredirect(False)
        self.root.iconify()

    def maximize(self):
        if self.maximized:
            self.root.geometry(self.normal_geometry)
            self.maximized = False
        else:
            self.normal_geometry = self.root.geometry()
            self.root.geometry(
                f"{self.root.winfo_screenwidth()}x{self.root.winfo_screenheight()-48}+0+0"
            )
            self.maximized = True
        self.root.after_idle(self.configure_frame)


def build(app, module):
    app.glass_surface = Dashboard(app, module)
