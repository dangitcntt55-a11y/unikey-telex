The UniKey project consists of following components:
- UniKey: Vietnamese keyboard program for Windows
- UVConverter: Universal Vietnamese Encoding Converter
- vnconv (used by UniKey, UVConverter): library for Vietnamese encoding conversion.

Official web site: http://unikey.org

These programs were released under the GNU General Public License!
Please be fair and repect the rules. I have spent hundreds of hours to write these programs.

You have to use VC.NET to build UniKey.

- Open the workspace newkey\newkey.sln
- Build NewKey project with configuration "Win32 Release" or "Win 32 Unicode Release".
Other configurations were not well tested.

From version 3.62, UniKey uses RtfIO library for converting rich texts. At the moment I cannot
release source code of this library. Therefore, this package includes only the binary library
in rtfio\rtfio.dll. You will need rtfio\rtfio.lib to build UniKey. The header file of 
this library is rtfio\intrtfio.h. To run UniKey, rtfio.dll must be in the same folder
as UniKey program. 

The official UniKey program on UniKey web site was compiled with RtfIO library inside, therefore
does not need rtfio.dll to run.

Build UVConverter in VC.NET
- Open the workspace uvconvert\uvconvert.vcproj
- Build

Build UVConverter in Linux:
- Go to directory uvconvert
- Issue command: make

For support, questions, please visit UniKey forum at: http://unikey.org/forum

Pham Kim Long 
unikey@gmail.com

--------------------------------------------------------------------------------
UNIKEY TELEX 4.9 (rewritten in Rust in 2026, not an official release)

The text above is about the original version, whose sources in C++ are no longer here.
Only the Telex input method and Unicode are left.

- engine\  what each key does to a word. No unsafe code
- core\    shortcuts, chat box of games, game detection, and link.rs: how the hook and the
           text service share the keys. No calls to the keyboard functions of Windows
- app\     bin\UniKeyGame.exe: keyboard hook, icon in the taskbar, settings, installer of the DLL
- dll\     bin\UniKeyTSF.dll: the text service (TSF), used everywhere except in games
- install\ puts the program into Windows and takes it out again. Used by app and setup
- setup\   dist\UniKeyTelex-Setup.exe: one file with everything, also these sources
- Build with MinGW-w64 and Rust: build.bat. Tests: build.bat test. Setup: build.bat dist
- core\tests\recordings contains what the version in C++ did, and core\tests\replay.rs checks that
  this version does the same. If a behaviour is changed on purpose, change the recording too
- User guide (Vietnamese): bin\HuongDan.txt, must be in the same folder as the program
