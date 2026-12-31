# >>> Term >>>
# Tells Term when a command starts and ends. Turn off its alerts for long commands to remove this.
if [[ $TERM_PROGRAM == term && $- == *i* ]]; then
  _term_start() {
    local line
    line=$(HISTTIMEFORMAT= builtin history 1)
    [[ $line =~ ^\ *[0-9]+\*?\ +(.*) ]] && line=${BASH_REMATCH[1]}
    line=${line//[[:cntrl:]]/ }
    line=${line:0:200}
    line=${line//%/%25}
    builtin printf '\e]133;C;cmdline_url=%s\a' "${line//;/%3B}"
  }
  _term_end() { local code=$?; builtin printf '\e]133;D;%s\a' "$code"; return "$code"; }
  PS0='$(_term_start)'$PS0
  PROMPT_COMMAND="_term_end${PROMPT_COMMAND:+; $PROMPT_COMMAND}"
fi
# <<< Term <<<
