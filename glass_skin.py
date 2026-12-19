"""Flight systems dashboard. All pages share one telemetry client."""

import os
import tkinter as tk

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


class Button(tk.Button):
    def set_disabled(self, disabled):
        self.config(state="disabled" if disabled else "normal")

    def set_text(self, text):
        self.config(text=text)

    def set_colors(self, bg=None, fg=None):
        self.config(bg=bg, fg=fg)


def button(parent, text, cmd, side="left", color=INK, **kw):
    b = Button(
        parent,
        text=text,
        command=cmd,
        bg=EDGE,
        fg=color,
        activebackground=SELECT,
        activeforeground=CYAN,
        disabledforeground="#728598",
        font=("Segoe UI", -14, "bold"),
        relief="flat",
        bd=0,
        padx=12,
        pady=8,
        cursor="hand2",
        highlightthickness=0,
        **kw,
    )
    b.pack(side=side, fill="x" if side == "top" else "none", padx=3, pady=3)
    return b


def card(parent, title):
    box = panel(parent, CARD, pad=16, gap=6)
    box.config(highlightbackground=EDGE, highlightthickness=1)
    label(box, title, 18, bold=True)
    return box


class Dashboard:
    def __init__(self, app, module):
        self.app, self.root, self.r = app, app.root, app.rwr
        root = self.root
        self.drag = self.resize = self.native_frame = None
        self.maximized = False
        root.configure(bg=BG)
        root.minsize(990, 650)
        root.geometry(
            f"{min(1220,root.winfo_screenwidth()-30)}x{min(790,root.winfo_screenheight()-72)}+12+12"
        )
        if os.name == "nt":
            from desktop_window import ManagedWindowFrame

            self.native_frame = ManagedWindowFrame(root)
            root.bind("<Map>", self.mapped, add="+")
        self.background = bar = panel(root, BAR, pad=8)
        brand = label(
            bar, "  ◬   SC OVERLAY    /    FLIGHT SYSTEMS", 15, CYAN, "left", True, True
        )
        if self.native_frame:
            for title, command in (
                ("×", app.on_close),
                ("□", self.maximize),
                ("—", self.minimize),
            ):
                button(bar, title, command, "right").config(bg=BAR)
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
            "  SC OVERLAY    /    v" + module.__version__,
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
        self.pages = {}
        self.links = {}
        self.r.load_controls()
        for group, items in (
            ("FLIGHT", ("Overview", "RWR setup", "Capacitor", "HUD layout")),
            ("APP", ("Hotkeys", "Telemetry", "Settings")),
        ):
            label(self.nav, group, 12, DIM, mono=True, pady=14)
            for name in items:
                self.links[name] = button(
                    self.nav,
                    name,
                    lambda n=name: self.show(n),
                    "top",
                    width=15,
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

        def select(value):
            var.set(value)
            control.config(text=names[value] + "   ▾")
            r.save()

        control = tk.Menubutton(
            parent,
            text=names[var.get()] + "   ▾",
            width=14,
            bg=EDGE,
            fg=INK,
            activebackground=SELECT,
            activeforeground=CYAN,
            font=("Segoe UI", -14),
            pady=7,
            cursor="hand2",
        )
        menu = tk.Menu(
            control,
            tearoff=False,
            bg=BAR,
            fg=INK,
            activebackground=SELECT,
            activeforeground=CYAN,
        )
        for value, title in names.items():
            menu.add_command(label=title, command=lambda v=value: select(v))
        control.config(menu=menu)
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
            box = tk.Frame(
                row,
                bg=CARD,
                padx=16,
                pady=12,
                highlightbackground=EDGE,
                highlightthickness=1,
            )
            box.grid(row=0, column=i, sticky="nsew", padx=(0, 12) if not i else 0)
            boxes.append(box)
        tones, hud = boxes
        line = panel(tones)
        label(line, "Warning tones", 18, INK, "left", True)
        button(line, "Stop test", lambda: r.test("Silent"), "right", CYAN)
        for key in ("Major steady", "Major flashing", "Minor"):
            line = panel(tones, gap=3)
            button(line, "▶", lambda k=key: r.test(r.values[k].get()), color=CYAN)
            label(line, "  " + key, 15, INK, "left", True)
            self.mapping(line, key)
        line = panel(tones, gap=5)
        label(line, "VOLUME  ", 12, DIM, "left", mono=True)
        percent = label(
            line, str(r.vol.get()) + "%", 14, CYAN, "right", mono=True, width=5
        )
        scale = tk.Scale(
            line,
            from_=0,
            to=100,
            orient="horizontal",
            variable=r.vol,
            showvalue=False,
            bg=CYAN,
            activebackground=INK,
            troughcolor=EDGE,
            bd=0,
            highlightthickness=0,
            width=10,
            sliderlength=14,
            command=lambda n: percent.config(text=n + "%"),
        )
        scale.pack(side="left", fill="x", expand=True)
        for event in ("<ButtonRelease-1>", "<KeyRelease>"):
            scale.bind(event, r.save)
        label(hud, "HUD preview", 18, bold=True)
        screen = tk.Canvas(
            hud,
            bg=BG,
            width=100,
            height=105,
            highlightthickness=1,
            highlightbackground=EDGE,
        )
        screen.pack(fill="x", pady=9)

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
        cm = card(page, "Countermeasures")
        line = panel(cm)
        self.switch = button(line, "", self.toggle, "right", CYAN)
        self.refresh_switch()
        label(
            line, "LOW / OUT     •     HUD only when ship power is on", 13, DIM, "left"
        )
        r.counts = {}
        columns = panel(cm)
        for key in ("FLARE", "NOISE"):
            col = panel(columns, side="left", fill="both", expand=True)
            r.counts[key] = label(
                col, key + "  —", 16, INK, "left", True, True, width=15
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
        label(page, "", 13, CYAN, textvariable=self.feedback)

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

    def step(self, var, amount):
        var.set(str(max(0, min(100, int(var.get()) + amount))))
        self.r.save()

    def toggle(self):
        self.r.toggle_hud()
        self.refresh_switch()

    def refresh_switch(self):
        self.switch.config(
            text="HUD warnings   " + ("ON" if self.r.hud_enabled else "OFF"),
            fg=CYAN if self.r.hud_enabled else DIM,
        )

    def telemetry(self):
        page = self.pages["Telemetry"]
        r = self.r
        box = card(page, "Local connection    /    127.0.0.1:2942")
        line = panel(box, gap=8)
        label(line, "Passphrase    ", 14, DIM, "left")
        r.key = tk.Entry(
            line,
            show="*",
            bg=BG,
            fg=INK,
            insertbackground=CYAN,
            relief="flat",
            font=("Consolas", -16),
        )
        r.key.pack(side="left", fill="x", expand=True, ipady=8)
        r.key.bind("<Return>", lambda e: r.toggle() if not r.stream else None)
        r.connect = button(line, "Connect", r.toggle, color=CYAN)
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
        box = card(self.pages["Overview"], "Capacitor monitoring")
        line = panel(box, gap=12)
        a.status_dot = label(line, "●  ", 17, CYAN, "left")
        a.status_label = label(line, "Ready", 17, CYAN, "left", True)
        button(box, "Capacitor", lambda: self.show("Capacitor"))
        box = card(self.pages["Capacitor"], "Weapon capacitor")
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
        box = card(self.pages["Settings"], "Application")
        button(box, "Updates", lambda: a.updater.open_settings())
        button(box, "Open data folder", self.r.folder_open)
        button(box, "Reset to defaults", a.reset_to_defaults, "right", "#ff8787")

    def mapped(self, event):
        if event.widget == self.root:
            self.native_frame.attach()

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


def build(app, module):
    app.glass_surface = Dashboard(app, module)
