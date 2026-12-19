"""Windows-only storage for the local game service, isolated from overlay files."""

import os

TARGET = "SC Capacitor Overlay/Telemetry/127.0.0.1:2942"


def running():
    if os.name != "nt":
        return False
    import psutil

    return any(
        (p.info.get("name") or "").lower() == "starcitizen.exe"
        for p in psutil.process_iter(["name"])
    )


def read():
    import win32cred

    try:
        blob = win32cred.CredRead(TARGET, win32cred.CRED_TYPE_GENERIC, 0)[
            "CredentialBlob"
        ]
        return blob.decode("utf-16-le") if isinstance(blob, bytes) else blob
    except Exception as exc:
        if getattr(exc, "winerror", None) == 1168:
            return ""
        raise


def save(key):
    import win32cred

    win32cred.CredWrite(
        dict(
            Type=win32cred.CRED_TYPE_GENERIC,
            TargetName=TARGET,
            UserName="LocalTelemetry",
            CredentialBlob=key.encode("utf-16-le"),
            Persist=win32cred.CRED_PERSIST_LOCAL_MACHINE,
        ),
        0,
    )


def forget():
    import win32cred

    try:
        win32cred.CredDelete(TARGET, win32cred.CRED_TYPE_GENERIC, 0)
    except Exception as exc:
        if getattr(exc, "winerror", None) != 1168:
            raise
