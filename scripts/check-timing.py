"""Loopback test of current-race JSON with a synthetic H.264 channel. macOS only."""
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path
from tempfile import TemporaryDirectory
from threading import Thread
import json
import os
import subprocess

class Handler(BaseHTTPRequestHandler):
    counts = {}
    def do_GET(self):
        count = self.counts.get(self.path, 0)
        self.counts[self.path] = count + 1
        stamps = [100, 650] if count else []
        if self.path == '/api/race/current':
            obj = {'race': {'raw_laps': {'0': [{'lap_time_stamp': t} for t in stamps]}}}
        elif self.path == '/api/v1/races/current':
            pilot = '0D46CC43-88EF-44AE-819F-B338F583A312'
            obj = {'id': '9302A675-7116-48C0-84EE-31886E52C4C9',
                   'pilots': [{'name': 'Luna', 'pilotId': pilot}],
                   'laps': [{'pilotId': pilot, 'raceTimeSeconds': t / 1000, 'valid': True} for t in stamps]}
        else:
            self.send_error(404)
            return
        data = json.dumps(obj).encode()
        self.send_response(200)
        self.send_header('Content-Type', 'application/json')
        self.send_header('Content-Length', str(len(data)))
        self.end_headers()
        self.wfile.write(data)

os.chdir(Path(__file__).resolve().parents[1])
with TemporaryDirectory() as folder, HTTPServer(('127.0.0.1', 0), Handler) as server:
    subprocess.run(['ffmpeg', '-v', 'error', '-f', 'lavfi', '-i', 'testsrc2=size=480x270:rate=30',
                    '-t', '3', '-c:v', 'libx264', '-preset', 'ultrafast', '-g', '30', '-f', 'h264',
                    folder + '/channel-1.h264'], check=True)
    Thread(target=server.serve_forever, daemon=True).start()
    try:
        subprocess.run(['swift', 'test', '--filter', 'timersWithVideo'], check=True,
                       env={**os.environ, 'LIVEVIEW_TEST_DIR': folder, 'STUDIO_TIMING_PORT': str(server.server_port)})
    finally:
        server.shutdown()
