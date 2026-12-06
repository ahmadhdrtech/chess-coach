@echo off
if not exist target\release\chess-coach.exe call build.bat
start "" target\release\chess-coach.exe
