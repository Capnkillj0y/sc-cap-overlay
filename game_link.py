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


def _read():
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


def _save(key):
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


def _forget():
    import win32cred

    try:
        win32cred.CredDelete(TARGET, win32cred.CRED_TYPE_GENERIC, 0)
    except Exception as exc:
        if getattr(exc, "winerror", None) != 1168:
            raise


def error_code(exc):
    # Native exceptions may contain input values. Expose only stable categories.
    n = getattr(exc, "winerror", None) or getattr(exc, "errno", None)
    return "Windows " + str(n) if isinstance(n, int) else type(exc).__name__


def _file(folder):
    from pathlib import Path

    return Path(folder) / "telemetry-key.dpapi"


def _decrypt(path):
    import win32crypt

    return win32crypt.CryptUnprotectData(path.read_bytes(), None, None, None, 1)[
        1
    ].decode("utf-8")


def _protect(folder, key):
    import tempfile
    import win32crypt

    path = _file(folder)
    # UI forbidden. Omit LOCAL_MACHINE so the blob is scoped to this Windows user.
    data = win32crypt.CryptProtectData(
        key.encode("utf-8"), "SC telemetry", None, None, None, 1
    )
    temp = None
    try:
        with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as out:
            temp = path.with_name(os.path.basename(out.name))
            out.write(data)
        if _decrypt(temp) != key:
            raise ValueError("DPAPI verification failed")
        temp.replace(path)
    finally:
        if temp:
            temp.unlink(missing_ok=True)


def read(folder):
    path = _file(folder)
    if path.exists():
        return _decrypt(path)
    return _read()


def save(key, folder):
    try:
        _save(key)
        if _read() != key:
            raise ValueError("Credential verification failed")
        _file(folder).unlink(missing_ok=True)
        return "Credential Manager"
    except Exception as primary:
        try:
            _protect(folder, key)
        except Exception as secondary:
            raise StorageError(
                error_code(primary) + " / " + error_code(secondary)
            ) from None
        return "Windows DPAPI"


class StorageError(Exception):
    pass


def forget(folder):
    try:
        _forget()
    finally:
        _file(folder).unlink(missing_ok=True)


def smoke_test():
    """Test the packaged Windows runtime without touching any user's real entry."""
    import secrets
    import tempfile

    global TARGET
    old = TARGET
    TARGET = "SC-Overlay-Test-" + secrets.token_hex(16)
    try:
        with tempfile.TemporaryDirectory() as folder:
            key = secrets.token_hex(24)
            save(key, folder)
            if read(folder) != key:
                raise RuntimeError("Key round trip failed")
            _protect(folder, key + "2")
            if read(folder) != key + "2":
                raise RuntimeError("Fallback round trip failed")
            forget(folder)
            if read(folder):
                raise RuntimeError("Key removal failed")
    finally:
        try:
            _forget()
        finally:
            TARGET = old
