"""Local onset extractor for the audio latency and drift measurement.

usage: python3 -I audio_onsets.py <file.wav>

Reads one PCM WAV file that the owner recorded on their own machine and prints
the times of its onsets in milliseconds as one line of JSON:

    {"onsets_ms": [312.0, 722.5], "count": 2}

The recording is game data and never leaves the machine: only these numbers do.
The script prints no sample, no excerpt of the file and no path, and it needs
Python 3 and nothing but the standard library (epic 015, TASK-276, D-12).

Exit codes: 0 done, 1 the file was refused or could not be read, 2 usage.

Method
------
1. The header is read and checked before any audio is read. Only integer PCM
   (format tag 1, or the extensible tag whose sub-format is PCM) of 8, 16, 24 or
   32 bits, 1 to 8 channels, 8000 to 192000 Hz is accepted.
2. The envelope is the largest absolute sample of any channel in each frame of
   about one millisecond (round(rate / 1000) sample frames), as a fraction of
   full scale.
3. The threshold is the larger of an absolute floor of 0.05 (about -26 dBFS)
   and a quarter of the loudest frame of the file. A file whose loudest frame
   is below the floor has no onsets.
4. An onset is a frame at or above the threshold whose previous frame is below
   it. An onset closer than 50 ms to the one before it is the same event and
   is dropped. The time is the start of the frame, so it is early by less than
   a frame plus the attack of the sound.

Limits, all checked from the header before the data is read: the file and the
declared data are at most 256 MiB, the recording at most one hour, the answer
at most 100000 onsets.
"""

import array
import json
import os
import struct
import sys
from typing import BinaryIO, Dict, List, Sequence, Tuple, Union

MAX_FILE_BYTES = 256 * 1024 * 1024
MAX_DATA_BYTES = 256 * 1024 * 1024
MAX_SECONDS = 3600
MAX_ONSETS = 100000
MAX_CHUNKS = 64
MIN_RATE = 8000
MAX_RATE = 192000
FLOOR = 0.05
RELATIVE = 0.25
REFRACTORY_MS = 50.0
FRAMES_PER_READ = 1024  # envelope frames read at a time: bounds the memory used

PCM_TAG = 1
EXTENSIBLE_TAG = 0xFFFE


class Refused(Exception):
    """The file cannot be used; the text is fixed and holds no input."""


def read_exact(handle: BinaryIO, count: int) -> bytes:
    data = handle.read(count)
    if len(data) != count:
        raise Refused("the file is shorter than its header says")
    return data


def read_header(handle: BinaryIO, file_size: int) -> Tuple[int, int, int, int, int]:
    """Returns (channels, rate, bits, data_offset, data_bytes)."""
    if file_size < 12:
        raise Refused("the file is too short for a WAV header")
    head = read_exact(handle, 12)
    if head[0:4] != b"RIFF" or head[8:12] != b"WAVE":
        raise Refused("the file is not a RIFF WAVE file")
    fmt = None
    position = 12
    for _ in range(MAX_CHUNKS):
        if position + 8 > file_size:
            break
        handle.seek(position)
        chunk_id, size = struct.unpack("<4sI", read_exact(handle, 8))
        body = position + 8
        if chunk_id == b"fmt ":
            if size < 16 or size > 64 or body + size > file_size:
                raise Refused("the format chunk is damaged")
            fmt = read_exact(handle, size)
        elif chunk_id == b"data":
            if fmt is None:
                raise Refused("the data chunk comes before the format chunk")
            if size > MAX_DATA_BYTES:
                raise Refused("the audio data is too large")
            return check_format(fmt, body, size, file_size)
        if body + size > file_size:
            raise Refused("a chunk is larger than the file")
        position = body + size + (size & 1)
    raise Refused("there is no usable data chunk")


def check_format(
    fmt: bytes, data_offset: int, data_bytes: int, file_size: int
) -> Tuple[int, int, int, int, int]:
    tag, channels, rate, _byte_rate, align, bits = struct.unpack("<HHIIHH", fmt[:16])
    if tag == EXTENSIBLE_TAG:
        if len(fmt) < 40:
            raise Refused("the format chunk is damaged")
        tag = struct.unpack("<H", fmt[24:26])[0]
    if tag != PCM_TAG:
        raise Refused("the audio is not PCM")
    if not 1 <= channels <= 8:
        raise Refused("the channel count is not supported")
    if not MIN_RATE <= rate <= MAX_RATE:
        raise Refused("the sample rate is not supported")
    if bits not in (8, 16, 24, 32):
        raise Refused("the sample size is not supported")
    if align != channels * bits // 8:
        raise Refused("the format chunk is damaged")
    if data_bytes // align > MAX_SECONDS * rate:
        raise Refused("the recording is too long")
    if data_offset + data_bytes > file_size:
        raise Refused("the audio data is shorter than its header says")
    return channels, rate, bits, data_offset, data_bytes - data_bytes % align


def samples_of(raw: bytes, bits: int) -> Tuple[array.array, int, int]:
    """Integer samples of one block and the full-scale value of the format."""
    if bits == 8:
        values = array.array("B", raw)
        return values, 128, 128
    if bits == 16:
        values = array.array("h")
        values.frombytes(raw)
        if sys.byteorder == "big":
            values.byteswap()
        return values, 0, 32768
    if bits == 24:
        padded = bytearray(len(raw) // 3 * 4)
        padded[1::4] = raw[0::3]
        padded[2::4] = raw[1::3]
        padded[3::4] = raw[2::3]
        values = array.array("i")
        values.frombytes(bytes(padded))
        if sys.byteorder == "big":
            values.byteswap()
        return values, 0, 2**31
    values = array.array("i")
    values.frombytes(raw)
    if sys.byteorder == "big":
        values.byteswap()
    return values, 0, 2**31


def envelope(
    handle: BinaryIO,
    channels: int,
    rate: int,
    bits: int,
    data_offset: int,
    data_bytes: int,
) -> Tuple[array.array, int]:
    """Peak of every frame of about a millisecond, as a fraction of full scale."""
    frame = max(1, round(rate / 1000))
    width = frame * channels
    block_bytes = FRAMES_PER_READ * width * (bits // 8)
    peaks = array.array("f")
    handle.seek(data_offset)
    left = data_bytes
    while left > 0:
        take = min(block_bytes, left)
        raw = read_exact(handle, take)
        left -= take
        values, centre, full = samples_of(raw, bits)
        for start in range(0, len(values), width):
            part = values[start:start + width]
            high = max(part) - centre
            low = centre - min(part)
            peaks.append(max(high, low) / full)
    return peaks, frame


def onsets_of(peaks: Sequence[float], frame: int, rate: int) -> List[float]:
    if not peaks:
        return []
    loudest = max(peaks)
    if loudest < FLOOR:
        return []
    threshold = max(FLOOR, RELATIVE * loudest)
    found = []
    last = None
    previous = 0.0
    for index, peak in enumerate(peaks):
        if peak >= threshold and previous < threshold:
            time_ms = index * frame * 1000.0 / rate
            if last is None or time_ms - last >= REFRACTORY_MS:
                found.append(round(time_ms, 3))
                last = time_ms
                if len(found) > MAX_ONSETS:
                    raise Refused("there are too many onsets")
        previous = peak
    return found


def run(path: str) -> Dict[str, Union[int, List[float]]]:
    try:
        handle = open(path, "rb")
    except OSError:
        raise Refused("the file cannot be opened")
    with handle:
        try:
            size = os.fstat(handle.fileno()).st_size
        except OSError:
            raise Refused("the file cannot be read")
        if size > MAX_FILE_BYTES:
            raise Refused("the file is too large")
        try:
            channels, rate, bits, offset, data_bytes = read_header(handle, size)
            peaks, frame = envelope(handle, channels, rate, bits, offset, data_bytes)
        except OSError:
            raise Refused("the file cannot be read")
    found = onsets_of(peaks, frame, rate)
    return {"onsets_ms": found, "count": len(found)}


def main(argv: Sequence[str]) -> int:
    if len(argv) != 2 or argv[1] in ("-h", "--help"):
        sys.stderr.write("usage: audio_onsets.py <file.wav>\n")
        return 2
    try:
        answer = run(argv[1])
    except Refused as why:
        sys.stderr.write("audio_onsets: %s\n" % why)
        return 1
    except MemoryError:
        sys.stderr.write("audio_onsets: the file needs too much memory\n")
        return 1
    # Bytes, so that the line ends in LF on every platform.
    sys.stdout.buffer.write((json.dumps(answer) + "\n").encode("ascii"))
    sys.stdout.buffer.flush()
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
