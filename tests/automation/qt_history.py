"""测试辅助：读取轻贴加密的 data/history.json（Issue #15，Windows DPAPI 当前用户）。

文件格式：8 字节魔数 b"QTHISTE1" + CryptProtectData(当前用户, entropy=b"qingtie.history.v1") 密文。
若读到旧版明文 JSON（不以魔数开头）则原样解析，兼容迁移前数据。
"""

import ctypes
import ctypes.wintypes as wt
import json
import os

MAGIC = b"QTHISTE1"
ENTROPY = b"qingtie.history.v1"
CRYPTPROTECT_UI_FORBIDDEN = 0x1


class DATA_BLOB(ctypes.Structure):
    _fields_ = [("cbData", wt.DWORD), ("pbData", ctypes.POINTER(ctypes.c_char))]


_crypt32 = ctypes.WinDLL("crypt32", use_last_error=True)
_crypt32.CryptUnprotectData.argtypes = [
    ctypes.POINTER(DATA_BLOB),
    ctypes.POINTER(wt.LPWSTR),
    ctypes.POINTER(DATA_BLOB),
    ctypes.c_void_p,
    ctypes.c_void_p,
    wt.DWORD,
    ctypes.POINTER(DATA_BLOB),
]
_crypt32.CryptUnprotectData.restype = wt.BOOL
_kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
_kernel32.LocalFree.argtypes = [ctypes.c_void_p]
_kernel32.LocalFree.restype = ctypes.c_void_p


def decrypt_history_bytes(raw):
    """把 history.json 原始字节还原成明文 JSON 字节。"""
    if not raw.startswith(MAGIC):
        return raw
    cipher = raw[len(MAGIC):]
    in_buf = ctypes.create_string_buffer(cipher, len(cipher))
    ent_buf = ctypes.create_string_buffer(ENTROPY, len(ENTROPY))
    in_blob = DATA_BLOB(len(cipher), ctypes.cast(in_buf, ctypes.POINTER(ctypes.c_char)))
    ent_blob = DATA_BLOB(len(ENTROPY), ctypes.cast(ent_buf, ctypes.POINTER(ctypes.c_char)))
    out = DATA_BLOB()
    ok = _crypt32.CryptUnprotectData(
        ctypes.byref(in_blob), None, ctypes.byref(ent_blob), None, None,
        CRYPTPROTECT_UI_FORBIDDEN, ctypes.byref(out),
    )
    if not ok:
        raise OSError(ctypes.get_last_error(), "DPAPI CryptUnprotectData 失败")
    try:
        return ctypes.string_at(out.pbData, out.cbData)
    finally:
        _kernel32.LocalFree(ctypes.cast(out.pbData, ctypes.c_void_p))


def read_history(data_dir):
    """读取 data_dir/history.json 并解密解析为列表；缺失或损坏返回 []。"""
    path = os.path.join(data_dir, "history.json")
    if not os.path.isfile(path):
        return []
    try:
        raw = open(path, "rb").read()
        plain = decrypt_history_bytes(raw)
        return json.loads(plain.decode("utf-8")) or []
    except Exception:
        return []


def read_history_file(path):
    if not os.path.isfile(path):
        return []
    try:
        raw = open(path, "rb").read()
        plain = decrypt_history_bytes(raw)
        return json.loads(plain.decode("utf-8")) or []
    except Exception:
        return []