"""Assetto Corsa 1.16 Python app. Runs in the sim's embedded Python 3.3."""

import mmap
import struct
import time

import ac
from acsys import CS


_HEADER = struct.Struct("<Iiii4f4f")
_CAR = struct.Struct("<i4f")
# Driver records are indexed by car ID, independently of connection order.
_DRIVER = struct.Struct("<5i64s")
_LIMIT = 128
_DRIVERS = _HEADER.size + _LIMIT * _CAR.size
_SIZE = _DRIVERS + _LIMIT * _DRIVER.size + 4
_MISSING = float("nan")
_page = None
_sequence = 0
_next_update = 0.0
_next_drivers = 0.0
_drivers = {}
_reported_error = False
_reported_states = set()


def acMain(ac_version):
    global _page, _next_update, _next_drivers
    _page = mmap.mmap(-1, _SIZE, r"Local\Ovelair_AC_v3")
    _page[:] = bytes(_SIZE)
    _next_update = 0.0
    _next_drivers = 0.0
    _drivers.clear()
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


def _integer(state, maximum, car=0):
    if state is None:
        return -1
    value = _read(car, state)
    if isinstance(value, (int, float)) and 0 <= value <= maximum and value == int(value):
        return int(value)
    return -1


def _query(car, method):
    try:
        return getattr(ac, method)(car)
    except Exception:
        # Some builds do not expose all per-opponent queries.
        return None


def _driver(car):
    name = _query(car, "getDriverName")
    if not isinstance(name, str):
        name = ""
    # Never split an encoded character at the fixed-size field boundary.
    encoded = name.encode("utf-8", "replace")[:64].decode("utf-8", "ignore")
    rank = _query(car, "getCarLeaderboardPosition")
    if not (isinstance(rank, (int, float)) and 0 <= rank <= _LIMIT
            and rank == int(rank)):
        rank = -1
    in_pit = _query(car, "isCarInPit")
    in_lane = _query(car, "isCarInPitlane")
    if in_lane is None:
        in_lane = _query(car, "isCarInPitline")
    pit = 1 if in_pit == 1 or in_lane == 1 else (
        0 if in_pit == 0 and in_lane == 0 else -1)
    return _DRIVER.pack(int(rank), _integer(CS.LapCount, 10000, car),
                        _integer(getattr(CS, "LastLap", None), 3600000, car),
                        _integer(getattr(CS, "BestLap", None), 3600000, car), pit,
                        encoded.encode("utf-8"))


def acUpdate(delta_t):
    global _sequence, _next_update, _next_drivers, _reported_error
    now = time.monotonic()
    if _page is None or now < _next_update:
        return
    _next_update = now + 1.0 / 30
    try:
        frame = bytearray(_SIZE)
        count = 0
        total = min(ac.getCarsCount(), _LIMIT)
        for car in list(_drivers):
            if car >= total:
                del _drivers[car]
        for car in range(total):
            if car and not ac.isConnected(car):
                _drivers.pop(car, None)
                continue
            x, y, z = _vector(car, CS.WorldPosition, 3)
            progress = _number(_read(car, CS.NormalizedSplinePosition))
            _CAR.pack_into(frame, _HEADER.size + count * _CAR.size,
                           car, x, y, z, progress)
            if now >= _next_drivers or car not in _drivers:
                _drivers[car] = _driver(car)
            start = _DRIVERS + car * _DRIVER.size
            frame[start:start + _DRIVER.size] = _drivers[car]
            count += 1
        if now >= _next_drivers:
            _next_drivers = now + 0.2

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
