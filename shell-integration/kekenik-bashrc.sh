# kekenik-script-version: 3
# Kekenik Terminal — rcfile wrapper for bash (Git Bash / MSYS2 / any bash started with `--rcfile`).
# `bash --login` ignores --rcfile, so when KEKENIK_LOGIN is set this wrapper replays what a login shell would read,
# then loads the user's ~/.bashrc and finally the Kekenik integration (OSC 7 / 9;9 / 133).
if [[ -n "${KEKENIK_LOGIN:-}" ]]; then
  [[ -r /etc/profile ]] && . /etc/profile
  if [[ -r "$HOME/.bash_profile" ]]; then . "$HOME/.bash_profile"
  elif [[ -r "$HOME/.bash_login" ]]; then . "$HOME/.bash_login"
  elif [[ -r "$HOME/.profile" ]]; then . "$HOME/.profile"
  elif [[ -r "$HOME/.bashrc" ]]; then . "$HOME/.bashrc"
  fi
else
  [[ -r "$HOME/.bashrc" ]] && . "$HOME/.bashrc"
fi
unset KEKENIK_LOGIN
if [[ -n "${KEKENIK_BASH_INTEGRATION:-}" && -r "$KEKENIK_BASH_INTEGRATION" ]]; then
  . "$KEKENIK_BASH_INTEGRATION"
fi
