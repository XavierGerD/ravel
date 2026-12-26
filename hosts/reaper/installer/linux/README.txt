Ravel @VERSION@ for REAPER on Linux (alpha)
https://github.com/XavierGerD/ravel

Install
  1. Start REAPER once, if it never was, then close it.
  2. In a terminal in this folder: ./install.sh
     It installs for you only, in ~/.config/REAPER: the Score Editor extension
     (UserPlugins/reaper_ScoreEditor.so). Its fonts are inside it.
     REAPER elsewhere (a portable install): ./install.sh --resource-path DIR
     (REAPER: Options > Show REAPER resource path).
  3. Start REAPER: the Score Editor opens, its action ("Ravel: Open/close the score editor")
     is in the Action list and its button at the end of the main toolbar.

Uninstall
  Close REAPER, then: ./install.sh --uninstall

Ravel is under the MIT license (LICENSE.txt); its fonts under their own (fonts/).
