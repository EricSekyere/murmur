# Developer mode and code dictation

Developer mode post-processes your transcription for programming: it
corrects tech terms, expands spoken symbols, removes fillers, and adds
casing commands. Turn it on in Settings under Developer Mode. A DEV badge
shows when it is active. Once you dictate into a file of a known language,
the badge names it, as in DEV · PY, so you can see which language's rules
your last phrase followed.

## Tech term correction

Developer mode fixes the capitalization and spelling of common technical
terms. It covers languages, frameworks, React hooks, acronyms, databases,
cloud tools, and AI tools.

| Say | Get |
| --- | --- |
| "typescript" | TypeScript |
| "github" | GitHub |
| "api" | API |
| "use state" | useState |
| "kubernetes" | Kubernetes |
| "postgres" | PostgreSQL |

In a code phrase, only corrections that are code themselves apply: "use
state" still becomes `useState`, but `url`, `django` and `lambda` keep the
spelling code needs. Strings are left as spoken, so a module name such as
`'react'` stays lowercase, and a comment gets every correction.

## Spoken symbol expansion

Spoken operators and punctuation become real symbols.

| Say | Get |
| --- | --- |
| "fat arrow" | `=>` |
| "thin arrow" | `->` |
| "triple equals" | `===` |
| "not equals" | `!=` |
| "double ampersand" | `&&` |
| "double colon" | `::` |
| "spread operator" | `...` |
| "optional chaining" | `?.` |
| "null coalescing" | `??` |
| "plus equals" | `+=` |
| "open paren" and "close paren" | `(` and `)` |
| "open bracket" and "close bracket" | `[` and `]` |
| "open brace" and "close brace" | `{` and `}` |
| "semicolon" | `;` |
| "underscore" | `_` |

Many more work the same way: "pipe" and "double pipe", "backtick",
"ampersand", "caret", "at sign", "hash", "dollar sign", "single quote",
"double quote", "backslash", "tab", and the rest of the common punctuation.
Multi-word symbols are matched first, so longer phrases win over shorter
ones.

Joiners attach on both sides: "foo underscore bar" becomes `foo_bar`,
"console dot log" becomes `console.log`, and "foo double colon bar" becomes
`foo::bar`. Binary operators have spaces: "ab equals c" becomes `ab = c`.
Parentheses and square brackets attach to the preceding identifier and their
contents; closing brackets, commas, semicolons, colons, and "period" attach
to the preceding text. "open paren x close paren" becomes `(x)`.
Quotes pair within each phrase: "single quote john single quote" becomes
`'john'`, with the same behavior for double quotes and backticks.

"Dash" and "hyphen" join words; "minus" is a spaced subtraction operator.
"Star" and "asterisk" are spaced multiplication operators.
"Times", "divided by", "to the power of" (or "double star"), and "empty
list" (or "empty array", "empty dict", "empty object") become `*`, `/`, `**`,
`[]` and `{}` only in a phrase that is already code, so "I said it three
times" stays a sentence. "Times" multiplies only between two values:
"for t in times" keeps the name.
"Slash" and "forward slash" join path components, as in `src/lib`.
"Open angle" and "close angle" form brackets (`Vec<T>`); "less than" and
"greater than" are spaced comparison operators.

Within a phrase, "new line" and "tab" preserve line breaks and tabs. In a
sentence, "tab" and "space" are ordinary words unless they start a line, so
"open a new tab" types the words while "new line tab return x" indents.
Whole-phrase editing commands such as "new line",
"new paragraph", and "press tab", plus snippet triggers, still work as
they do outside developer mode. Prefix a command or snippet with "literally"
to type its words instead: "literally new line" types `new line`.

## Casing commands

Casing keywords reformat the words that follow them.

| Say | Get |
| --- | --- |
| "camel get user name" | `getUserName` |
| "snake get user name" | `get_user_name` |
| "pascal user service" | `UserService` |
| "kebab my component" | `my-component` |
| "upper max retries" | `MAX_RETRIES` |

An optional "case" is accepted after the style: "camel case get user name"
also produces `getUserName`. Existing camel boundaries are respected:
"snake use state" produces `use_state`, while "camel use state" produces
`useState`.

The keyword collects words until the next casing keyword, a stop word (like
"and" or "the"), a symbol, punctuation, a line break, a tab, or the end of
the phrase. "as", "extends" and "implements" end a name too, so "class
pascal user extends pascal base" produces `class User extends Base`. Numbers
stay part of the name: "camel base 64 encode" produces `base64Encode`. "snake max size equals 10" produces `max_size = 10`, and
"camel get user open paren id close paren" produces `getUser(id)`.

After "dot", a casing keyword names the member: "items dot camel for each"
produces `items.forEach`. In a code phrase a name may start with "is", "on",
"to", "for", "with" or "from", so "camel is valid equals true" produces
`isValid = true`. After "the", "a" or a word like "my" or "her", the casing
words are plain English: "the upper floor" and "a camel driver" stay as
spoken.

## Code phrases and numbers

A phrase that uses a code symbol or a casing keyword is treated as code.
Sentence punctuation alone ("comma", "period") does not count, so ordinary
sentences keep their shape.

On Windows, Murmur also reads the open file's language from the window title
of VS Code and its forks (Cursor, Windsurf, VSCodium), Sublime Text,
Notepad++, and the JetBrains IDEs. In a Python, JavaScript, TypeScript, Rust,
Go, or Java file, a phrase that opens with one of the language's keywords is
code too, so "for i in x" needs no symbol. A phrase that reads as an English
sentence, such as "If the tests fail, fix them", stays a sentence, so the
editor's chat panel is unaffected. So does a lone keyword such as
"Continue.", which is as likely a reply to a chat assistant; use code mode
when it is code.

In a code phrase:

- The speech model's sentence formatting is removed: the first word is not
  capitalized and the closing full stop is dropped. "X equals thirteen"
  produces `x = 13`, not `X = thirteen.` Say "pascal" for a type name at the
  start, as in "pascal vec open angle T close angle" for `Vec<T>`.
- Spoken letters are variables, so "for I in X" produces `for i in x`. Say
  "capital" for an uppercase letter: "x equals capital T" produces `x = T`.
  Type parameters inside angle brackets keep their capital (`Vec<T>`), and
  comments and strings keep the letters as spoken.
- Spoken numbers become digits, however you say them. "one hundred twenty",
  "one hundred and twenty", "a hundred twenty", "one twenty", and
  "one two zero" all produce `120`, as does a `120` the model already wrote.
  "twenty-four", "nineteen eighty four", "four oh four", "twelve hundred",
  "three point one four", and "negative five" work too.
- Number words stay words where they read as words: inside a name
  ("camel get one item" produces `getOneItem`, "foo underscore one" produces
  `foo_one`), before an ordinal ("the twenty fifth"), and as the pronoun
  ("the one", "one of them").

"equals" and "equal" both produce `=`, and the same holds for their
compound forms such as "not equal" and "greater than or equals".
Comparisons can also be spoken character by character or as English:
"equals equals" and "is equal to" produce `==`, "is not equal to" produces
`!=`, and "is greater than or equal to" produces `>=`.

## Language rules

When Murmur knows the open file's language, a code phrase follows that
language's own spelling and layout:

- **Python:** "true", "false" and "none" become `True`, `False` and `None`.
  A line that opens a block ends with a colon: "if x greater than ten" types
  `if x > 10:`, "else if" types `elif`, and "def main" types `def main():`.
  A statement after the condition stays on its line, so "if done, return"
  types `if done: return`.
  "f double quote hello double quote" types `f"hello"`.
- **JavaScript, TypeScript, Java, Go and Rust:** "and", "or" and "not" become
  `&&`, `||` and `!`. JavaScript, TypeScript and Java wrap a condition in
  parentheses: "if x triple equals y open brace" types `if (x === y) {`.
  JavaScript and TypeScript space the inside of braces, as in
  `import { useState } from 'react'`.
- **Every language:** "mod" and "modulo" become `%`, except where Rust's
  `mod` declares a module. A comment gets one space after its marker, and in
  Python an inline comment sits two spaces after the code: `x = 1  # default`.

## Code mode

Developer mode guesses, phrase by phrase, whether you are dictating code.
When you know you are, press [[Ctrl+Shift+Comma]] or choose **Dictation >
Code Mode** to turn on code mode. A CODE tag sits on the floating pill and a
"Code mode" badge shows in the main window until you turn it off the same
way; both name the language of your last phrase (CODE · PY). Code mode works
whether or not developer mode is on, and it is off again after Murmur
restarts. While command mode is on, phrases are commands.

In code mode:

- Every phrase is code, so "Continue." types `continue`.
- Plain words become one name in the style of the open file's language:
  "max size equals ten" types `max_size = 10` in Python and Rust, and
  `maxSize = 10` in JavaScript, TypeScript, Go, and Java. Keywords stay
  apart, so "return max size" types `return max_size`, and a casing keyword
  you say still wins.
- A name after `class`, `new`, `extends`, `except` and the like is a type,
  so "class user" types `class User` and "new map" types `new Map`.
- "comment" at the start of a phrase opens a comment: "comment fix this
  later" types `# fix this later` in Python and `// fix this later` in the
  C family.
- "at" at the start of a phrase is a decorator: "at property" types
  `@property`, and in Java "at override" types `@Override`.
- Plain words are not joined into names inside strings and comments; a
  casing keyword you say there still applies.
- "literally" keeps the next word as spoken: "x equals literally dot" types
  `x = dot`.

### Say what you want

You don't have to speak syntax. In code mode, a phrase that describes one
statement becomes that statement, written the way the file's language
writes it:

| You say | Python | JavaScript |
|---|---|---|
| "loop over the users" | `for user in users:` | `for (const user of users) {` |
| "for each item in cart" | `for item in cart:` | `for (const item of cart) {` |
| "repeat three times" | `for _ in range(3):` | `for (let i = 0; i < 3; i++) {` |
| "for i from one to ten" | `for i in range(1, 10):` | `for (let i = 1; i < 10; i++) {` |
| "set max size to ten" | `max_size = 10` | `maxSize = 10` |
| "increment count" | `count += 1` | `count++` |
| "add ten to score" | `score += 10` | `score += 10` |
| "call show results with sum and count" | `show_results(sum, count)` | `showResults(sum, count)` |
| "print total", "log total to the console" | `print(total)` | `console.log(total)` |
| "define a function called get user taking id" | `def get_user(id):` | `function getUser(id) {` |
| "create a class called user account" | `class UserAccount:` | `class UserAccount {` |
| "if done then return" | `if done: return` | `if (done) return` |

Go, Rust and Java get their own forms too, such as `for _, user := range
users {`, `println!("{}", total)` and `System.out.println(total)`. A loop
"from one to ten" stops before ten, as Python's `range` does. Say one
statement per phrase, and say the types of a Go, Rust or Java function's
parameters yourself. Syntax still works as before: "print open paren x close
paren" types `print(x)`.

### Name the language

Start a phrase with "in" and a language to write it in that language: "in
Python, loop over users" types `for user in users:` whatever window you are
in. Say "in Python" on its own to set the language without typing anything;
the badge shows it. Murmur remembers the language for that window, so an
untitled file or a browser editor needs it only once, even if you switch
away and come back. Other windows, and files whose name shows their
language, use their own. Python, JavaScript, TypeScript, Rust, Go and Java
can be named.

When Murmur cannot tell the file's language and you have not named one,
outside a supported editor or on macOS and Linux, words stay apart as spoken,
because a terminal command is words too. On macOS and Linux a named language
covers only its own phrase.

## Filler removal

Developer mode strips hesitations like "um" and "uh", collapses stuttered
function words ("the the" to "the"), and drops fillers such as "you know",
"basically", "actually", and "literally". The result is cleaner
code-oriented text without you trailing off.

A leading "literally" that escapes a command or snippet is preserved until
routing, even when the model inserts a comma after it. A single-letter `m`
is kept as an identifier; elongated hesitations such as "mm" and "mmm" are
still removed.

## Clean up speech for prose

Outside developer mode, the Clean up speech setting does a lighter pass on
ordinary dictation: it removes "um" and "uh" disfluencies and formats spoken
number lists, while leaving meaningful words alone. Turn it off for fully
verbatim text.

> **Note:** Developer mode always runs its own fuller cleanup regardless of
> this toggle.

## Spoken number lists

When you dictate "number one ... number two ..." with at least two
sequential markers, Murmur turns it into a numbered list. This is
deliberately conservative and only fires on the explicit "number N" form, so
mentioning a number in normal prose is never reshaped.

## Per-app developer mode

You do not have to toggle developer mode by hand for each app.

> **Tip:** App Profiles can switch developer mode on automatically for your
> editor and off for chat, based on the focused window. See the per-app
> profiles help for details.
