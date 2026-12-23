"""Reserve the Windows UI thread for WebView2 before Tk, audio or .NET loads.

PyInstaller runs this file as the first custom runtime hook. Source launches
import it directly. Keep it independent of the app's third-party modules.
"""

import atexit
import ctypes
import sys


def initialize_sta(ole32):
    # COINIT_APARTMENTTHREADED. pywin32 also consults sys.coinit_flags.
    sys.coinit_flags = 2
    initialize = ole32.CoInitializeEx
    initialize.argtypes = (ctypes.c_void_p, ctypes.c_uint32)
    initialize.restype = ctypes.c_int32
    result = initialize(None, sys.coinit_flags)
    if result in (0, 1):  # S_OK and S_FALSE both require a matching uninitialize.
        ole32.CoUninitialize.argtypes = ()
        ole32.CoUninitialize.restype = None
        atexit.register(ole32.CoUninitialize)
    return result


if sys.platform == "win32":
    initialize_sta(ctypes.WinDLL("ole32"))
