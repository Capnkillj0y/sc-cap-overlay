"""Refresh Orbit's own window and shortcuts, leaving user pins and custom icons alone."""

import ctypes
import os
from pathlib import Path
import sys
from ctypes import wintypes as wt

ICON_NAME = "Orbit-Glass.ico"
LINK_NAME = "RWR-X.lnk"
LEGACY_LINK = "SC Capacitor Overlay.lnk"


def set_window_icons(root, hwnd):
    path = getattr(root, "_orbit_icon", None)
    if not path:
        return
    user = ctypes.windll.user32
    load = user.LoadImageW
    load.argtypes = [
        wt.HINSTANCE,
        wt.LPCWSTR,
        wt.UINT,
        ctypes.c_int,
        ctypes.c_int,
        wt.UINT,
    ]
    load.restype = wt.HANDLE
    send = user.SendMessageW
    send.argtypes = [wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM]
    send.restype = ctypes.c_ssize_t
    # Keep both handles valid across native window recreation until process exit.
    if not hasattr(root, "_orbit_handles"):
        root._orbit_handles = [
            load(
                None,
                path,
                1,
                user.GetSystemMetrics(metric),
                user.GetSystemMetrics(metric + 1),
                0x10,
            )
            for metric in (49, 11)  # SM_CXSMICON and SM_CXICON
        ]
    for kind, handle in enumerate(root._orbit_handles):
        if handle:
            send(hwnd, 0x80, kind, handle)  # WM_SETICON


def notify_item(path):
    notify = ctypes.windll.shell32.SHChangeNotify
    notify.argtypes = [wt.LONG, wt.UINT, wt.LPCWSTR, ctypes.c_void_p]
    notify.restype = None
    notify(0x2000, 0x5, str(path), None)  # SHCNE_UPDATEITEM, SHCNF_PATHW


def migrate_link(link, exe, source, destination):
    target, _ = link.GetPath(0)
    location, index = link.GetIconLocation()
    if not target or Path(target) != exe or index != 0:
        return False
    if location and Path(os.path.expandvars(location)) != exe:
        return False
    # The auto-updater replaces only the EXE. Supply the sidecar on older installs.
    if not destination.exists():
        with destination.open("xb") as output:
            output.write(source.read_bytes())
    if destination.read_bytes() != source.read_bytes():
        return False
    link.SetIconLocation(str(destination), 0)
    return True


def refresh_link(path, exe, source, link, file, *, pinned=False):
    file.Load(str(path))
    target, _ = link.GetPath(0)
    if not target or Path(target) != exe:
        return
    destination = exe.with_name(ICON_NAME)
    if not pinned and migrate_link(link, exe, source, destination):
        file.Save(str(path), 1)
    # Explorer can still show the old image even for an already migrated link.
    notify_item(path)


def refresh_shortcuts(source):
    if not getattr(sys, "frozen", False):
        return
    exe = Path(sys.executable)
    try:
        notify_item(exe)
        import pythoncom
        from win32com.shell import shell, shellcon

        destination = exe.with_name(ICON_NAME)
        if destination.is_file():
            notify_item(destination)
        folders = [
            (shellcon.CSIDL_DESKTOPDIRECTORY, Path(), False),
            (shellcon.CSIDL_PROGRAMS, Path(), False),
            (shellcon.CSIDL_APPDATA,
             Path("Microsoft/Internet Explorer/Quick Launch/User Pinned/TaskBar"), True),
        ]
    except Exception as exc:
        print("Shortcut refresh unavailable:", type(exc).__name__)
        return

    for folder, relative, pinned in folders:
        try:
            path = Path(shell.SHGetFolderPath(0, folder, None, 0)) / relative / LINK_NAME
            if not path.is_file():
                path = path.with_name(LEGACY_LINK)
            if not path.is_file():
                continue
            link = pythoncom.CoCreateInstance(
                shell.CLSID_ShellLink,
                None,
                pythoncom.CLSCTX_INPROC_SERVER,
                shell.IID_IShellLink,
            )
            file = link.QueryInterface(pythoncom.IID_IPersistFile)
            refresh_link(path, exe, Path(source), link, file, pinned=pinned)
        except Exception as exc:
            print("Shortcut refresh unavailable for folder", folder, type(exc).__name__)
