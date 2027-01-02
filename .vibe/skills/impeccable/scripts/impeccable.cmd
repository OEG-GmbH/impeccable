@echo off
setlocal
rem Impeccable launcher (Windows), this fork. Runs exactly one engine:
rem bin\windows-<arch>\impeccable.exe next to this file, verified via certutil
rem against engine-checksums.txt next to this file. There is no other
rem candidate (no IMPECCABLE_BIN, no user cache, no PATH lookup) and no
rem download: a missing or unverified binary stops the launcher with a message.
rem - Hash and run open the path twice. Unlike the sh launcher, this file does
rem   not check owner and ACLs (no portable way in batch); the fork ships no
rem   Windows build, so engine-checksums.txt lists no Windows digest and this
rem   launcher refuses to run anything until one is added.
rem - Exit status: 3 when no binary is installed next to this file, 127 when
rem   one is there but refused; otherwise the engine's own status.
rem
rem Structure notes:
rem - No multi-line parenthesized blocks: cmd expands %var% at block parse
rem   time. Linear goto flow keeps every expansion on its own line, and avoids
rem   delayed expansion eating ! characters in user arguments.
rem - The binary is hashed on every run: there is no stamp cache, so nothing
rem   next to the binary can vouch for it and this file writes nothing beside
rem   it. On ARM64 the arm64 digest is checked first and the x64 digest is the
rem   fallback (Windows on ARM runs x64 binaries).
if not defined IMPECCABLE_SKILL_DIR set "IMPECCABLE_SKILL_DIR=%~dp0.."
if not defined IMPECCABLE_SELF set "IMPECCABLE_SELF=%~f0"
set "arch=x64"
if /I "%PROCESSOR_ARCHITECTURE%"=="ARM64" set "arch=arm64"

set "version="
if exist "%~dp0VERSION" set /p version=<"%~dp0VERSION"
<<<<<<< HEAD
if not defined version goto no_version
=======
set "sibling_arch=%arch%"
:try_sibling
set "bin=%~dp0bin\windows-%sibling_arch%\impeccable.exe"
set "probe_version="
if not exist "%bin%" goto next_sibling
if defined IMPECCABLE_LAUNCHER_PROBE goto sibling_ok
if not defined version goto sibling_ok
call :probe "%bin%"
if "%probe_version%"=="%version%" goto sibling_ok
if not defined probe_version set "probe_version=unknown"
echo impeccable: skipping "%bin%": it reports engine %probe_version% but this skill pins %version%; delete it to stop this warning 1>&2
goto next_sibling
:sibling_ok
set "run=%bin%"
goto run
:next_sibling
rem Windows on ARM runs x64 binaries, and offline bundles ship only that one.
if not "%sibling_arch%"=="arm64" goto no_sibling
set "sibling_arch=x64"
goto try_sibling
:no_sibling

set "home_bin=%USERPROFILE%\.impeccable\bin\impeccable.exe"
if not exist "%home_bin%" goto no_home_bin
if defined IMPECCABLE_LAUNCHER_PROBE goto no_home_bin
call :probe "%home_bin%"
if not "%probe_ok%"=="1" goto home_bin_stale
if not defined version goto home_bin_ok
if "%probe_version%"=="%version%" goto home_bin_ok
:home_bin_stale
if not defined version goto no_home_bin
if not defined probe_version set "probe_version=unknown"
echo impeccable: skipping "%home_bin%": it reports engine %probe_version% but this skill pins %version%; delete it to stop this warning 1>&2
goto no_home_bin
:home_bin_ok
set "run=%home_bin%"
goto run
:no_home_bin

if not defined IMPECCABLE_HOME set "IMPECCABLE_HOME=%USERPROFILE%\.impeccable"
set "cached=%IMPECCABLE_HOME%\bin\%version%\impeccable.exe"
>>>>>>> a4c486206b5f17c7aab885bc314046352c62877a
set "asset=impeccable-windows-%arch%.exe"
set "manifest=%~dp0engine-checksums.txt"
call :read_expected
set "run=%~dp0bin\windows-%arch%\impeccable.exe"
rem Existence first: a launcher-only copy says "not installed" even when the
rem manifest lists no digest for this platform yet.
if not exist "%run%" goto no_binary
if not defined expected if not defined expected_x64 goto no_checksum
call :sha256 "%run%" "%TEMP%\impeccable-hash-%RANDOM%%RANDOM%.txt"
if not defined actual goto cannot_hash
if /I "%actual%"=="%expected%" goto run
if /I "%actual%"=="%expected_x64%" goto run
echo impeccable: checksum mismatch for "%run%" (sha256 %actual%, "%manifest%" expects %expected%); refusing to run it 1>&2
exit /b 127
<<<<<<< HEAD
:run
"%run%" %*
exit /b %errorlevel%
=======

:verify_refuse
call :check_download
if errorlevel 1 exit /b 127
call :discard_staging
echo impeccable: cannot verify %url% (certutil could not hash it); refusing the unverified download 1>&2
exit /b 127

:fetch_url
rem Only curl's exit code is used here. The answering server chooses what
rem http.txt holds (a redirect sets the effective URL), so nothing reads it
rem unless :download_failed has to explain a failure.
curl.exe -fsSL --retry 2 -w "%%{http_code} %%{url_effective} %%{errormsg}" -o "%part%" "%url%" >"%staging%\http.txt" 2>nul
set "fetch_result=%errorlevel%"
exit /b %fetch_result%
>>>>>>> a4c486206b5f17c7aab885bc314046352c62877a

:read_expected
rem Sets expected (and, on ARM64, expected_x64: Windows on ARM runs x64
rem binaries) from engine-checksums.txt.
call :manifest_digest "%asset%" expected
set "expected_x64="
if "%arch%"=="arm64" call :manifest_digest impeccable-windows-x64.exe expected_x64
exit /b 0

:manifest_digest
rem Sets the variable named %2 to the digest the first engine-checksums.txt
rem line for this version and asset %1 records, empty when there is none.
set "%~2="
if not exist "%manifest%" exit /b 0
for /f "usebackq tokens=1-3" %%a in ("%manifest%") do if "%%a"=="%version%" if /I "%%b"=="%~1" if not defined %~2 set "%~2=%%c"
exit /b 0

:sha256
rem Sets actual to the sha256 of %~1, empty when certutil fails. %~2 is the
rem scratch file for its output. Check certutil's status before parsing: its
<<<<<<< HEAD
rem error text on stdout is not a digest. certutil is called by its full path:
rem MSYS2 puts NSS's unrelated certutil ahead of System32 on PATH, and cmd
rem looks in the working directory first (upstream #2236, #1735).
=======
rem error text on stdout is not a digest.
rem certutil is called by its full path: MSYS2 puts NSS's unrelated certutil
rem ahead of System32 on PATH, which hashes nothing (#2236).
>>>>>>> a4c486206b5f17c7aab885bc314046352c62877a
set "actual="
"%SystemRoot%\System32\certutil.exe" -hashfile "%~1" SHA256 >"%~2" 2>nul
if errorlevel 1 goto sha256_done
for /f "usebackq skip=1 delims=" %%h in ("%~2") do if not defined actual set "actual=%%h"
if not defined actual goto sha256_done
set "actual=%actual: =%"
:sha256_done
del "%~2" >nul 2>nul
exit /b 0

:no_version
echo impeccable: no engine version in "%~dp0VERSION"; refusing to run 1>&2
exit /b 127

:no_checksum
echo impeccable: no checksum for engine %version% (%asset%) in "%manifest%"; refusing to run 1>&2
exit /b 127

:no_binary
echo impeccable: engine %version% is not installed: no binary at "%run%" 1>&2
echo impeccable: the fork downloads nothing. Copy the fork build of %asset% there; its sha256 must be the one "%manifest%" lists. 1>&2
if not defined expected if not defined expected_x64 echo impeccable: "%manifest%" lists no digest for engine %version% asset %asset% yet; add the fork build's sha256 there as well. 1>&2
exit /b 3

<<<<<<< HEAD
:cannot_hash
echo impeccable: cannot verify "%run%" (certutil could not hash it); refusing to run it 1>&2
=======
:staging_write_failed
call :discard_staging

:cache_write_failed
echo impeccable: engine %version% is not installed; cannot write to cache directory: "%IMPECCABLE_HOME%\bin\%version%" 1>&2
goto setup_failed

:curl_missing
echo impeccable: cannot download engine %version%; curl.exe is unavailable. 1>&2
goto setup_failed

:download_failed
rem http.txt is the server's text, and a percent sign pastes a value into the
rem line before cmd parses it, so a quote or an ampersand in a redirect target
rem would run as a command. Never expand what is read from it with percent
rem signs, and never put it in a for set, which cmd splits into strings and
rem commands. It is stored from for variables with delayed expansion off, then
rem read back with delayed expansion on. cmd parses neither as commands.
setlocal DisableDelayedExpansion
set "http_status="
set "host_text="
set "download_host="
set "curl_error="
for /f "usebackq tokens=1" %%a in ("%staging%\http.txt") do set "http_status=%%a"
for /f "usebackq tokens=2,*" %%a in ("%staging%\http.txt") do set "curl_error=%%b"
rem Token 3 is the authority after scheme://.
for /f "usebackq tokens=3 delims=/ " %%a in ("%staging%\http.txt") do set "host_text=%%a"
call :discard_staging
setlocal EnableDelayedExpansion
if not "!http_status:~0,1!"=="5" goto download_generic
if "!http_status:~2,1!"=="" goto download_generic
rem Drop userinfo, then copy the host one character at a time up to its port.
rem A bracketed IPv6 host contains colons that are not port separators.
if not defined host_text goto download_generic
set "host_text=!host_text:*@=!"
if not defined host_text goto download_generic
set "host_end=:"
if "!host_text:~0,1!"=="[" set "host_end=]"
set "host_at=0"
:download_host_char
set "host_char=!host_text:~%host_at%,1!"
if not defined host_char goto download_host_done
if "!host_char!"=="!host_end!" goto download_host_done
set "download_host=!download_host!!host_char!"
set /a host_at+=1
if %host_at% LSS 255 goto download_host_char
:download_host_done
if "!host_end!"=="]" set "download_host=!download_host!]"
if not defined download_host goto download_generic
if /I "!download_host!"=="github.com" goto download_github
if /I "!download_host:~-11!"==".github.com" goto download_github
if /I "!download_host!"=="githubusercontent.com" goto download_github
if /I "!download_host:~-22!"==".githubusercontent.com" goto download_github
echo impeccable: could not download engine %version%: !download_host! is failing right now (HTTP !http_status!), a server error on !download_host!'s side. Try again later. 1>&2
exit /b 127
:download_github
echo impeccable: could not download engine %version%: GitHub's downloads are failing right now (HTTP !http_status! from !download_host!). This is an outage on GitHub's side, not a problem with your setup or the CLI, so updating won't help. Check https://www.githubstatus.com and run the same command again once GitHub has recovered. 1>&2
exit /b 127
:download_generic
if defined curl_error set "curl_error=: !curl_error!"
echo impeccable: could not download engine %version% from !url! (curl exit %fetch_result%!curl_error!); check network access and the release URL. 1>&2
endlocal

:setup_failed
if defined openai_plugin_root call :openai_sandbox_fallback %*
if defined openai_plugin_root if not errorlevel 1 exit /b 0
echo Engine %version% setup needs network access and write permission to "%IMPECCABLE_HOME%\bin\%version%". 1>&2
echo Run this launcher ("%~f0") with engine-probe in a terminal that has those permissions, then retry the original command. 1>&2
echo Alternatively, set IMPECCABLE_HOME to a writable cache location, or IMPECCABLE_BIN to a preinstalled engine binary. 1>&2
exit /b 127

:fail
if defined openai_plugin_root call :openai_sandbox_fallback %*
if defined openai_plugin_root if not errorlevel 1 exit /b 0
echo impeccable: no engine binary found (looked in %bin%, %cached%, PATH). 1>&2
echo Download impeccable-windows-%arch%.exe from https://github.com/pbakaus/impeccable/releases (tag engine-v%version%) and save it as %cached%, or set IMPECCABLE_BIN to a preinstalled engine binary. Docs: https://impeccable.style 1>&2
>>>>>>> a4c486206b5f17c7aab885bc314046352c62877a
exit /b 127
