# kekenik-script-version: 3
# Kekenik Terminal — bash shell integration (Git Bash, WSL, MSYS2).
# Emits OSC 7 / OSC 9;9 (cwd) and OSC 133 (A prompt start, B prompt end, C command executed, D;<code>).
# Chains with an existing PROMPT_COMMAND / PS0 / PS1 instead of replacing them.
[[ $- == *i* ]] || return 0
[[ -n "${__kekenik_loaded:-}" ]] && return 0
__kekenik_loaded=1
export TERM_PROGRAM=Kekenik
export KEKENIK_SHELL_INTEGRATION=1
__kekenik_first=1

__kekenik_urlencode() {
  local LC_ALL=C s="$1" i c out=''
  for ((i = 0; i < ${#s}; i++)); do
    c="${s:i:1}"
    case "$c" in
      [a-zA-Z0-9.~_/-]) out+="$c" ;;
      *) printf -v c '%%%02X' "'$c"; out+="$c" ;;
    esac
  done
  printf '%s' "$out"
}

# Directory reports: OSC 7 always (WSL: the distro name is the URL host, so the app knows it is a Linux path);
# Git Bash / MSYS additionally sends OSC 9;9 with the Windows path (`pwd -W`), which wins over the MSYS path of OSC 7.
__kekenik_report_cwd() {
  local enc host
  enc="$(__kekenik_urlencode "$PWD")"
  if [[ -n "${WSL_DISTRO_NAME:-}" ]]; then
    printf '\e]7;file://%s%s\e\\' "$WSL_DISTRO_NAME" "$enc"
    return 0
  fi
  host="${HOSTNAME:-localhost}"
  printf '\e]7;file://%s%s\e\\' "$host" "$enc"
  if [[ "$PWD" != "${__kekenik_last_pwd:-}" ]]; then   # `pwd -W` forks on MSYS: only recompute after a cd
    __kekenik_last_pwd="$PWD"
    __kekenik_win_pwd=
    local w
    if w="$(pwd -W 2>/dev/null)" && [[ "$w" == [A-Za-z]:* ]]; then __kekenik_win_pwd="${w//\//\\}"; fi
  fi
  if [[ -n "$__kekenik_win_pwd" ]]; then printf '\e]9;9;"%s"\e\\' "$__kekenik_win_pwd"; fi
}

__kekenik_precmd() {
  local code=$?
  if [[ -z "$__kekenik_first" ]]; then printf '\e]133;D;%s\a' "$code"; fi
  __kekenik_first=
  __kekenik_report_cwd
  # (re)wrap PS1 with the prompt markers; prompt frameworks may have replaced it since the last prompt
  case "$PS1" in
    *'133;A'*) ;;
    *) PS1='\[\e]133;A\a\]'"$PS1"'\[\e]133;B\a\]' ;;
  esac
  return "$code"
}

# PS0 is printed after Enter and before the command runs → OSC 133;C
case "${PS0:-}" in
  *'133;C'*) ;;
  *) PS0=$'\e]133;C\a'"${PS0:-}" ;;
esac

if [[ "$(declare -p PROMPT_COMMAND 2>/dev/null)" == "declare -a"* ]]; then
  PROMPT_COMMAND=(__kekenik_precmd "${PROMPT_COMMAND[@]}")
else
  PROMPT_COMMAND="__kekenik_precmd${PROMPT_COMMAND:+;$PROMPT_COMMAND}"
fi
