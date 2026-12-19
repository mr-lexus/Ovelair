"""Assetto Corsa 1.16 Python app. Runs in the sim's embedded Python 3.3."""

import mmap
import struct
import time

import ac
from acsys import CS


_HEADER = struct.Struct("<Iiii4f4f")
_CAR = struct.Struct("<i4f")
_LIMIT = 128
_SIZE = _HEADER.size + _LIMIT * _CAR.size + 4
_MISSING = float("nan")
_page = None
_sequence = 0
_next_update = 0.0
_reported_error = False
_reported_states = set()


def acMain(ac_version):
    global _page, _next_update
    _page = mmap.mmap(-1, _SIZE, r"Local\Ovelair_AC_v2")
    _page[:] = bytes(_SIZE)
    _next_update = 0.0
    _reported_states.clear()
    return "Ovelair"


def _read(car, state):
    try:
        return ac.getCarState(car, state)
    except Exception as error:
        # A driver can leave while we are reading a frame. Keep the other cars.
        if state not in _reported_states:
            ac.log("Ovelair: car {0}, state {1}: {2}".format(car, state, error))
            _reported_states.add(state)
        return None


def _number(value):
    return value if isinstance(value, (int, float)) else _MISSING


def _vector(car, state, size):
    values = _read(car, state)
    if isinstance(values, (tuple, list)) and len(values) == size:
        return tuple(_number(value) for value in values)
    return (_MISSING,) * size


def _integer(state, maximum):
    value = _read(0, state)
    if isinstance(value, (int, float)) and 0 <= value <= maximum and value == int(value):
        return int(value)
    return -1


def acUpdate(delta_t):
    global _sequence, _next_update, _reported_error
    now = time.monotonic()
    if _page is None or now < _next_update:
        return
    _next_update = now + 1.0 / 30
    try:
        frame = bytearray(_SIZE)
        count = 0
        for car in range(min(ac.getCarsCount(), _LIMIT)):
            if car and not ac.isConnected(car):
                continue
            x, y, z = _vector(car, CS.WorldPosition, 3)
            progress = _number(_read(car, CS.NormalizedSplinePosition))
            _CAR.pack_into(frame, _HEADER.size + count * _CAR.size,
                           car, x, y, z, progress)
            count += 1

        ratios = _vector(0, CS.SlipRatio, 4)
        angles = _vector(0, CS.SlipAngle, 4)
        _sequence = _sequence % 0xffffffff + 1
        _HEADER.pack_into(frame, 0, _sequence, count,
                          _integer(CS.LapCount, 10000),
                          _integer(CS.LapInvalidated, 1),
                          ratios[0], ratios[1], ratios[2], ratios[3],
                          angles[0], angles[1], angles[2], angles[3])
        # Matching counters let the reader reject partial writes.
        struct.pack_into("<I", frame, _SIZE - 4, _sequence)
        _page[:] = frame
        _reported_error = False
    except Exception as error:
        if not _reported_error:
            ac.log("Ovelair: " + str(error))
            _reported_error = True
        _next_update = now + 1.0


def acShutdown():
    global _page
    if _page is not None:
        _page[:] = bytes(_SIZE)
        _page.close()
        _page = None
