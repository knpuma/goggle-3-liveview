"""Run four isolated loopback RTSP/TCP H.264 sources against the macOS pipeline."""
import os
from pathlib import Path
import re
import select
import socket
import struct
import subprocess
import tempfile
import threading
import time


def simulate(server, index, stopped):
    stream = subprocess.check_output([
        'ffmpeg', '-v', 'error', '-f', 'lavfi', '-i', f'color={["red","blue","green","yellow"][index]}:size=480x270',
        '-frames:v', '1', '-c:v', 'libx264', '-preset', 'ultrafast', '-tune', 'zerolatency', '-f', 'h264', '-'])
    units = [u for u in re.split(b'\x00\x00\x00?\x01', stream) if u]
    conn, _ = server.accept()
    with conn:
        playing = False
        sequence = frame = 0
        while True:
            if select.select([conn], [], [], 1 / 25 if playing else 10)[0]:
                request = b''
                while b'\r\n\r\n' not in request:
                    chunk = conn.recv(4096)
                    if not chunk:
                        return
                    request += chunk
                method = request.split()[0]
                cseq = re.search(rb'CSeq: (\d+)', request)[1]
                extra = body = b''
                if method == b'DESCRIBE':
                    extra = b'Content-Type: application/sdp\r\n'
                    body = b'v=0\r\nm=video 0 RTP/AVP 96\r\na=rtpmap:96 H264/90000\r\na=control:trackID=0\r\n'
                elif method == b'SETUP':
                    extra = b'Transport: RTP/AVP/TCP;unicast;interleaved=0-1\r\nSession: test;timeout=6\r\n'
                elif method == b'PLAY':
                    playing = True
                elif method == b'TEARDOWN':
                    stopped.add(index)
                    return
                conn.sendall(b'RTSP/1.0 200 OK\r\nCSeq: ' + cseq + b'\r\n' + extra
                             + b'Content-Length: %d\r\n\r\n' % len(body) + body)
            elif playing:
                for n, unit in enumerate(units):
                    marker = 128 if n == len(units) - 1 else 0
                    packet = struct.pack('!BBHII', 128, marker | 96, sequence, frame * 3600, index + 10) + unit
                    conn.sendall(b'$\x00' + struct.pack('!H', len(packet)) + packet)
                    sequence += 1
                frame += 1


with tempfile.TemporaryDirectory() as root:
    servers, stopped = [], set()
    # Reserve four consecutive ports to simulate one router on a private network.
    for attempt in range(50):
        try:
            for channel in range(4):
                listener = socket.socket()
                servers.append(listener)
                listener.bind(('127.0.0.1', base + channel if channel else 0))
                listener.listen()
                if channel == 0:
                    base = listener.getsockname()[1]
            break
        except (OSError, OverflowError):
            for listener in servers:
                listener.close()
            servers.clear()
    else:
        raise RuntimeError("Could not reserve four consecutive loopback ports")
    for channel, listener in enumerate(servers):
        threading.Thread(target=simulate, args=(listener, channel, stopped), daemon=True).start()
    ports = ','.join(str(s.getsockname()[1]) for s in servers)
    subprocess.run(['swift', 'test', '--no-parallel', '--filter', 'fourWiFiSessions'], check=True,
                   env=dict(os.environ, STUDIO_WIFI_PORTS=ports, LIVEVIEW_TEST_DIR=root))
    time.sleep(.25)
    assert len(stopped) == 4, stopped
    recordings = list(Path(root).rglob('WIFI*.mp4'))
    assert len(recordings) == 1, recordings
    stamps = subprocess.check_output(['ffprobe', '-v', 'error', '-show_entries', 'packet=dts',
                                      '-of', 'csv=p=0', '-select_streams', 'v', recordings[0]])
    times = list(map(int, stamps.split()))
    assert len(times) > 5 and all(a < b for a, b in zip(times, times[1:])), times
    subprocess.run(['ffmpeg', '-v', 'error', '-xerror', '-i', recordings[0],
                    '-enc_time_base', 'demux', '-f', 'null', '-'], check=True)
    print('Four sessions, four TEARDOWN requests, one decodable MP4.')
