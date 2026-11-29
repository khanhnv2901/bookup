#!/usr/bin/env python3
"""Tên cũ của sidecar (các gói đã phát hành còn gọi tên này). Mã thật nằm ở voice_server.py cùng thư mục."""
import os
import runpy

runpy.run_path(os.path.join(os.path.dirname(os.path.abspath(__file__)), "voice_server.py"), run_name="__main__")
