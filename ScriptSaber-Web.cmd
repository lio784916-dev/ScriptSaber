@echo off
setlocal
title ScriptSaber Web Preview
node "%~dp0tools\ServeWeb.mjs" --open
if errorlevel 1 pause
