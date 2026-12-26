Ravel @VERSION@ for Linux (alpha)
https://github.com/XavierGerD/ravel

Ravel engraves the score of a MIDI file and lets you edit it, on its own (this app) or in REAPER.

Needs
  GTK 4.8 or later and ALSA (Debian 12, Ubuntu 23.04, Fedora 37 and later have both), and to hear the
  score a General MIDI SoundFont: sudo apt install fluid-soundfont-gm (Fedora: sudo dnf install
  fluid-soundfont-gm). Another .sf2 file: set RAVEL_SOUNDFONT to its path, or put it in
  ~/.local/share/soundfonts.

Install
  In a terminal in this folder: ./install.sh
  It installs for you only: ~/.local/bin/ravel, and Ravel in your applications. Or run ./ravel from here.

Uninstall
  ./install.sh --uninstall

Ravel is under the MIT license (LICENSE.txt); its fonts (inside it) under their own (fonts/).
