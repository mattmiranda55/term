# >>> Term >>>
# Tells Term when a command starts and ends. Turn off its alerts for long commands to remove this.
if [[ $TERM_PROGRAM == term ]]; then
  autoload -Uz add-zsh-hook
  _term_start() {
    local line=${${1//[[:cntrl:]]/ }[1,200]}
    builtin printf '\e]133;C;cmdline_url=%s\a' "${${line//\%/%25}//;/%3B}"
  }
  _term_end() { builtin printf '\e]133;D;%s\a' "$?" }
  add-zsh-hook preexec _term_start
  add-zsh-hook precmd _term_end
fi
# <<< Term <<<
