//! Every language by a function of its own. Written by `UPDATE_GRAMMARS=1 cargo test -p telar-grammars bake`, not by hand.

use telar_components::{Grammar, Grammars};

use crate::grammar;
use crate::syntax::Syntax;

/// The languages most code is written in, beside the ones a block of code reads by itself: Bourne Again Shell (bash), CSS, Diff, Go, HTML, JSON, JavaScript, Python, SQL, TOML, TypeScript, TypeScriptReact, YAML.
#[rustfmt::skip]
pub fn common() -> Grammars { Grammars::default().with(yaml()).with(typescript()).with(tsx()).with(toml()).with(sql()).with(python()).with(json()).with(javascript()).with(html()).with(go()).with(diff()).with(css()).with(bash()) }

/// Every language of the plugin, beside the ones a block of code reads by itself. Several times the size of [`common`], which is what an application downloaded by its users wants.
#[rustfmt::skip]
pub fn all() -> Grammars { Grammars::default().with(actionscript()).with(acucobol()).with(ada()).with(apache_conf()).with(applescript()).with(asciidoc_asciidoctor()).with(asp()).with(authorized_keys()).with(awk()).with(bibtex()).with(cabal()).with(caddyfile()).with(camlp4()).with(cfml()).with(clojure()).with(cmake()).with(cmake_c_header()).with(cmake_cpp_header()).with(cmakecache()).with(cobol()).with(coffeescript()).with(comma_separated_values()).with(command_help()).with(cpuinfo()).with(crontab()).with(crystal()).with(cue()).with(d()).with(dart()).with(debsources()).with(dir()).with(dockerfile_with_bash()).with(dotenv()).with(elixir()).with(elm()).with(email()).with(erlang()).with(fish()).with(fortran_fixed_form()).with(fortran_modern()).with(fortran_namelist()).with(fstab()).with(gdscript_godot_engine()).with(git_attributes()).with(git_commit()).with(git_config()).with(git_ignore()).with(git_link()).with(git_log()).with(git_mailmap()).with(git_rebase_todo()).with(glsl()).with(gnuplot()).with(gomod()).with(gosum()).with(graphql()).with(graphviz_dot()).with(groff_troff()).with(groovy()).with(group()).with(haskell()).with(highlight_non_printables()).with(html_asp()).with(html_eex()).with(html_erlang()).with(html_jinja2()).with(html_rails()).with(html_tcl()).with(html_twig()).with(http_request_and_response()).with(idris()).with(ini()).with(java_properties()).with(java_server_page_jsp()).with(javascript_rails()).with(jcl()).with(jinja2()).with(jq()).with(jsonnet()).with(julia()).with(known_hosts()).with(kotlin()).with(latex_log()).with(lean_4()).with(less()).with(lisp()).with(literate_haskell()).with(livescript()).with(llvm()).with(log()).with(lua()).with(manpage()).with(matlab()).with(mediawiki()).with(meminfo()).with(multimarkdown()).with(nant_build_file()).with(nginx()).with(nim()).with(ninja()).with(nix()).with(nsis()).with(ocaml()).with(ocamllex()).with(ocamlyacc()).with(odin()).with(opencobol()).with(orgmode()).with(pascal()).with(passwd()).with(perl()).with(php()).with(pipe_separated_values()).with(private_key()).with(protocol_buffer()).with(protocol_buffer_text()).with(puppet()).with(purescript()).with(qml()).with(r()).with(r_console()).with(racket()).with(rd_r_documentation()).with(rego()).with(regular_expression()).with(requirements_txt()).with(resolv()).with(restructuredtext()).with(robot_framework()).with(ruby_haml()).with(ruby_on_rails()).with(ruby_slim()).with(sass()).with(scala()).with(scss()).with(semi_colon_separated_values()).with(separated_values()).with(sml()).with(solidity()).with(sql_rails()).with(ssh_config()).with(sshd_config()).with(strace()).with(stylus()).with(svelte()).with(swift()).with(syslog()).with(systemverilog()).with(tab_separated_values()).with(tcl()).with(terraform()).with(tex()).with(textile()).with(todo_txt()).with(typst()).with(unit_test_report()).with(varlink()).with(verilog()).with(vhdl()).with(viml()).with(vue_component()).with(vyper()).with(wgsl()).with(x86_64_assembly()).with(xml()).with(zig()).with(ruby()).with(objective_cpp()).with(objective_c()).with(markdown()).with(makefile()).with(latex()).with(java()).with(f_sharp()).with(dockerfile()).with(cpp()).with(c_sharp()).with(c()).with(batch()).with(yaml()).with(typescript()).with(tsx()).with(toml()).with(sql()).with(python()).with(json()).with(javascript()).with(html()).with(go()).with(diff()).with(css()).with(bash()) }

/// ActionScript.
pub fn actionscript() -> Grammar {
    grammar(&ACTIONSCRIPT)
}

/// ACUCOBOL.
pub fn acucobol() -> Grammar {
    grammar(&ACUCOBOL)
}

/// Ada.
pub fn ada() -> Grammar {
    grammar(&ADA)
}

/// Apache Conf.
pub fn apache_conf() -> Grammar {
    grammar(&APACHE_CONF)
}

/// AppleScript.
pub fn applescript() -> Grammar {
    grammar(&APPLESCRIPT)
}

/// AsciiDoc (Asciidoctor).
pub fn asciidoc_asciidoctor() -> Grammar {
    grammar(&ASCIIDOC_ASCIIDOCTOR)
}

/// ASP.
pub fn asp() -> Grammar {
    grammar(&ASP)
}

/// Authorized Keys.
pub fn authorized_keys() -> Grammar {
    grammar(&AUTHORIZED_KEYS)
}

/// AWK.
pub fn awk() -> Grammar {
    grammar(&AWK)
}

/// Bourne Again Shell (bash).
pub fn bash() -> Grammar {
    grammar(&BASH)
}

/// Batch File.
pub fn batch() -> Grammar {
    grammar(&BATCH)
}

/// BibTeX.
pub fn bibtex() -> Grammar {
    grammar(&BIBTEX)
}

/// C.
pub fn c() -> Grammar {
    grammar(&C)
}

/// C#.
pub fn c_sharp() -> Grammar {
    grammar(&C_SHARP)
}

/// Cabal.
pub fn cabal() -> Grammar {
    grammar(&CABAL)
}

/// Caddyfile.
pub fn caddyfile() -> Grammar {
    grammar(&CADDYFILE)
}

/// camlp4.
pub fn camlp4() -> Grammar {
    grammar(&CAMLP4)
}

/// CFML.
pub fn cfml() -> Grammar {
    grammar(&CFML)
}

/// Clojure.
pub fn clojure() -> Grammar {
    grammar(&CLOJURE)
}

/// CMake.
pub fn cmake() -> Grammar {
    grammar(&CMAKE)
}

/// CMake C Header.
pub fn cmake_c_header() -> Grammar {
    grammar(&CMAKE_C_HEADER)
}

/// CMake C++ Header.
pub fn cmake_cpp_header() -> Grammar {
    grammar(&CMAKE_CPP_HEADER)
}

/// CMakeCache.
pub fn cmakecache() -> Grammar {
    grammar(&CMAKECACHE)
}

/// COBOL.
pub fn cobol() -> Grammar {
    grammar(&COBOL)
}

/// CoffeeScript.
pub fn coffeescript() -> Grammar {
    grammar(&COFFEESCRIPT)
}

/// Comma Separated Values.
pub fn comma_separated_values() -> Grammar {
    grammar(&COMMA_SEPARATED_VALUES)
}

/// Command Help.
pub fn command_help() -> Grammar {
    grammar(&COMMAND_HELP)
}

/// C++.
pub fn cpp() -> Grammar {
    grammar(&CPP)
}

/// CpuInfo.
pub fn cpuinfo() -> Grammar {
    grammar(&CPUINFO)
}

/// Crontab.
pub fn crontab() -> Grammar {
    grammar(&CRONTAB)
}

/// Crystal.
pub fn crystal() -> Grammar {
    grammar(&CRYSTAL)
}

/// CSS.
pub fn css() -> Grammar {
    grammar(&CSS)
}

/// CUE.
pub fn cue() -> Grammar {
    grammar(&CUE)
}

/// D.
pub fn d() -> Grammar {
    grammar(&D)
}

/// Dart.
pub fn dart() -> Grammar {
    grammar(&DART)
}

/// debsources.
pub fn debsources() -> Grammar {
    grammar(&DEBSOURCES)
}

/// Diff.
pub fn diff() -> Grammar {
    grammar(&DIFF)
}

/// dir.
pub fn dir() -> Grammar {
    grammar(&DIR)
}

/// Dockerfile.
pub fn dockerfile() -> Grammar {
    grammar(&DOCKERFILE)
}

/// Dockerfile (with bash).
pub fn dockerfile_with_bash() -> Grammar {
    grammar(&DOCKERFILE_WITH_BASH)
}

/// DotENV.
pub fn dotenv() -> Grammar {
    grammar(&DOTENV)
}

/// Elixir.
pub fn elixir() -> Grammar {
    grammar(&ELIXIR)
}

/// Elm.
pub fn elm() -> Grammar {
    grammar(&ELM)
}

/// Email.
pub fn email() -> Grammar {
    grammar(&EMAIL)
}

/// Erlang.
pub fn erlang() -> Grammar {
    grammar(&ERLANG)
}

/// F#.
pub fn f_sharp() -> Grammar {
    grammar(&F_SHARP)
}

/// Fish.
pub fn fish() -> Grammar {
    grammar(&FISH)
}

/// Fortran (Fixed Form).
pub fn fortran_fixed_form() -> Grammar {
    grammar(&FORTRAN_FIXED_FORM)
}

/// Fortran (Modern).
pub fn fortran_modern() -> Grammar {
    grammar(&FORTRAN_MODERN)
}

/// Fortran Namelist.
pub fn fortran_namelist() -> Grammar {
    grammar(&FORTRAN_NAMELIST)
}

/// fstab.
pub fn fstab() -> Grammar {
    grammar(&FSTAB)
}

/// GDScript (Godot Engine).
pub fn gdscript_godot_engine() -> Grammar {
    grammar(&GDSCRIPT_GODOT_ENGINE)
}

/// Git Attributes.
pub fn git_attributes() -> Grammar {
    grammar(&GIT_ATTRIBUTES)
}

/// Git Commit.
pub fn git_commit() -> Grammar {
    grammar(&GIT_COMMIT)
}

/// Git Config.
pub fn git_config() -> Grammar {
    grammar(&GIT_CONFIG)
}

/// Git Ignore.
pub fn git_ignore() -> Grammar {
    grammar(&GIT_IGNORE)
}

/// Git Link.
pub fn git_link() -> Grammar {
    grammar(&GIT_LINK)
}

/// Git Log.
pub fn git_log() -> Grammar {
    grammar(&GIT_LOG)
}

/// Git Mailmap.
pub fn git_mailmap() -> Grammar {
    grammar(&GIT_MAILMAP)
}

/// Git Rebase Todo.
pub fn git_rebase_todo() -> Grammar {
    grammar(&GIT_REBASE_TODO)
}

/// GLSL.
pub fn glsl() -> Grammar {
    grammar(&GLSL)
}

/// gnuplot.
pub fn gnuplot() -> Grammar {
    grammar(&GNUPLOT)
}

/// Go.
pub fn go() -> Grammar {
    grammar(&GO)
}

/// Gomod.
pub fn gomod() -> Grammar {
    grammar(&GOMOD)
}

/// Gosum.
pub fn gosum() -> Grammar {
    grammar(&GOSUM)
}

/// GraphQL.
pub fn graphql() -> Grammar {
    grammar(&GRAPHQL)
}

/// Graphviz (DOT).
pub fn graphviz_dot() -> Grammar {
    grammar(&GRAPHVIZ_DOT)
}

/// Groff/troff.
pub fn groff_troff() -> Grammar {
    grammar(&GROFF_TROFF)
}

/// Groovy.
pub fn groovy() -> Grammar {
    grammar(&GROOVY)
}

/// group.
pub fn group() -> Grammar {
    grammar(&GROUP)
}

/// Haskell.
pub fn haskell() -> Grammar {
    grammar(&HASKELL)
}

/// Highlight non-printables.
pub fn highlight_non_printables() -> Grammar {
    grammar(&HIGHLIGHT_NON_PRINTABLES)
}

/// HTML.
pub fn html() -> Grammar {
    grammar(&HTML)
}

/// HTML (ASP).
pub fn html_asp() -> Grammar {
    grammar(&HTML_ASP)
}

/// HTML (EEx).
pub fn html_eex() -> Grammar {
    grammar(&HTML_EEX)
}

/// HTML (Erlang).
pub fn html_erlang() -> Grammar {
    grammar(&HTML_ERLANG)
}

/// HTML (Jinja2).
pub fn html_jinja2() -> Grammar {
    grammar(&HTML_JINJA2)
}

/// HTML (Rails).
pub fn html_rails() -> Grammar {
    grammar(&HTML_RAILS)
}

/// HTML (Tcl).
pub fn html_tcl() -> Grammar {
    grammar(&HTML_TCL)
}

/// HTML (Twig).
pub fn html_twig() -> Grammar {
    grammar(&HTML_TWIG)
}

/// HTTP Request and Response.
pub fn http_request_and_response() -> Grammar {
    grammar(&HTTP_REQUEST_AND_RESPONSE)
}

/// Idris.
pub fn idris() -> Grammar {
    grammar(&IDRIS)
}

/// INI.
pub fn ini() -> Grammar {
    grammar(&INI)
}

/// Java.
pub fn java() -> Grammar {
    grammar(&JAVA)
}

/// Java Properties.
pub fn java_properties() -> Grammar {
    grammar(&JAVA_PROPERTIES)
}

/// Java Server Page (JSP).
pub fn java_server_page_jsp() -> Grammar {
    grammar(&JAVA_SERVER_PAGE_JSP)
}

/// JavaScript.
pub fn javascript() -> Grammar {
    grammar(&JAVASCRIPT)
}

/// JavaScript (Rails).
pub fn javascript_rails() -> Grammar {
    grammar(&JAVASCRIPT_RAILS)
}

/// jcl.
pub fn jcl() -> Grammar {
    grammar(&JCL)
}

/// Jinja2.
pub fn jinja2() -> Grammar {
    grammar(&JINJA2)
}

/// JQ.
pub fn jq() -> Grammar {
    grammar(&JQ)
}

/// JSON.
pub fn json() -> Grammar {
    grammar(&JSON)
}

/// jsonnet.
pub fn jsonnet() -> Grammar {
    grammar(&JSONNET)
}

/// Julia.
pub fn julia() -> Grammar {
    grammar(&JULIA)
}

/// Known Hosts.
pub fn known_hosts() -> Grammar {
    grammar(&KNOWN_HOSTS)
}

/// Kotlin.
pub fn kotlin() -> Grammar {
    grammar(&KOTLIN)
}

/// LaTeX.
pub fn latex() -> Grammar {
    grammar(&LATEX)
}

/// LaTeX Log.
pub fn latex_log() -> Grammar {
    grammar(&LATEX_LOG)
}

/// Lean 4.
pub fn lean_4() -> Grammar {
    grammar(&LEAN_4)
}

/// Less.
pub fn less() -> Grammar {
    grammar(&LESS)
}

/// Lisp.
pub fn lisp() -> Grammar {
    grammar(&LISP)
}

/// Literate Haskell.
pub fn literate_haskell() -> Grammar {
    grammar(&LITERATE_HASKELL)
}

/// LiveScript.
pub fn livescript() -> Grammar {
    grammar(&LIVESCRIPT)
}

/// LLVM.
pub fn llvm() -> Grammar {
    grammar(&LLVM)
}

/// log.
pub fn log() -> Grammar {
    grammar(&LOG)
}

/// Lua.
pub fn lua() -> Grammar {
    grammar(&LUA)
}

/// Makefile.
pub fn makefile() -> Grammar {
    grammar(&MAKEFILE)
}

/// Manpage.
pub fn manpage() -> Grammar {
    grammar(&MANPAGE)
}

/// Markdown.
pub fn markdown() -> Grammar {
    grammar(&MARKDOWN)
}

/// MATLAB.
pub fn matlab() -> Grammar {
    grammar(&MATLAB)
}

/// MediaWiki.
pub fn mediawiki() -> Grammar {
    grammar(&MEDIAWIKI)
}

/// MemInfo.
pub fn meminfo() -> Grammar {
    grammar(&MEMINFO)
}

/// MultiMarkdown.
pub fn multimarkdown() -> Grammar {
    grammar(&MULTIMARKDOWN)
}

/// NAnt Build File.
pub fn nant_build_file() -> Grammar {
    grammar(&NANT_BUILD_FILE)
}

/// nginx.
pub fn nginx() -> Grammar {
    grammar(&NGINX)
}

/// Nim.
pub fn nim() -> Grammar {
    grammar(&NIM)
}

/// Ninja.
pub fn ninja() -> Grammar {
    grammar(&NINJA)
}

/// Nix.
pub fn nix() -> Grammar {
    grammar(&NIX)
}

/// NSIS.
pub fn nsis() -> Grammar {
    grammar(&NSIS)
}

/// Objective-C.
pub fn objective_c() -> Grammar {
    grammar(&OBJECTIVE_C)
}

/// Objective-C++.
pub fn objective_cpp() -> Grammar {
    grammar(&OBJECTIVE_CPP)
}

/// OCaml.
pub fn ocaml() -> Grammar {
    grammar(&OCAML)
}

/// OCamllex.
pub fn ocamllex() -> Grammar {
    grammar(&OCAMLLEX)
}

/// OCamlyacc.
pub fn ocamlyacc() -> Grammar {
    grammar(&OCAMLYACC)
}

/// Odin.
pub fn odin() -> Grammar {
    grammar(&ODIN)
}

/// OpenCOBOL.
pub fn opencobol() -> Grammar {
    grammar(&OPENCOBOL)
}

/// orgmode.
pub fn orgmode() -> Grammar {
    grammar(&ORGMODE)
}

/// Pascal.
pub fn pascal() -> Grammar {
    grammar(&PASCAL)
}

/// passwd.
pub fn passwd() -> Grammar {
    grammar(&PASSWD)
}

/// Perl.
pub fn perl() -> Grammar {
    grammar(&PERL)
}

/// PHP.
pub fn php() -> Grammar {
    grammar(&PHP)
}

/// Pipe Separated Values.
pub fn pipe_separated_values() -> Grammar {
    grammar(&PIPE_SEPARATED_VALUES)
}

/// Private Key.
pub fn private_key() -> Grammar {
    grammar(&PRIVATE_KEY)
}

/// Protocol Buffer.
pub fn protocol_buffer() -> Grammar {
    grammar(&PROTOCOL_BUFFER)
}

/// Protocol Buffer (TEXT).
pub fn protocol_buffer_text() -> Grammar {
    grammar(&PROTOCOL_BUFFER_TEXT)
}

/// Puppet.
pub fn puppet() -> Grammar {
    grammar(&PUPPET)
}

/// PureScript.
pub fn purescript() -> Grammar {
    grammar(&PURESCRIPT)
}

/// Python.
pub fn python() -> Grammar {
    grammar(&PYTHON)
}

/// QML.
pub fn qml() -> Grammar {
    grammar(&QML)
}

/// R.
pub fn r() -> Grammar {
    grammar(&R)
}

/// R Console.
pub fn r_console() -> Grammar {
    grammar(&R_CONSOLE)
}

/// Racket.
pub fn racket() -> Grammar {
    grammar(&RACKET)
}

/// Rd (R Documentation).
pub fn rd_r_documentation() -> Grammar {
    grammar(&RD_R_DOCUMENTATION)
}

/// Rego.
pub fn rego() -> Grammar {
    grammar(&REGO)
}

/// Regular Expression.
pub fn regular_expression() -> Grammar {
    grammar(&REGULAR_EXPRESSION)
}

/// Requirements.txt.
pub fn requirements_txt() -> Grammar {
    grammar(&REQUIREMENTS_TXT)
}

/// resolv.
pub fn resolv() -> Grammar {
    grammar(&RESOLV)
}

/// reStructuredText.
pub fn restructuredtext() -> Grammar {
    grammar(&RESTRUCTUREDTEXT)
}

/// Robot Framework.
pub fn robot_framework() -> Grammar {
    grammar(&ROBOT_FRAMEWORK)
}

/// Ruby.
pub fn ruby() -> Grammar {
    grammar(&RUBY)
}

/// Ruby Haml.
pub fn ruby_haml() -> Grammar {
    grammar(&RUBY_HAML)
}

/// Ruby on Rails.
pub fn ruby_on_rails() -> Grammar {
    grammar(&RUBY_ON_RAILS)
}

/// Ruby Slim.
pub fn ruby_slim() -> Grammar {
    grammar(&RUBY_SLIM)
}

/// Sass.
pub fn sass() -> Grammar {
    grammar(&SASS)
}

/// Scala.
pub fn scala() -> Grammar {
    grammar(&SCALA)
}

/// SCSS.
pub fn scss() -> Grammar {
    grammar(&SCSS)
}

/// Semi-Colon Separated Values.
pub fn semi_colon_separated_values() -> Grammar {
    grammar(&SEMI_COLON_SEPARATED_VALUES)
}

/// Separated Values.
pub fn separated_values() -> Grammar {
    grammar(&SEPARATED_VALUES)
}

/// SML.
pub fn sml() -> Grammar {
    grammar(&SML)
}

/// Solidity.
pub fn solidity() -> Grammar {
    grammar(&SOLIDITY)
}

/// SQL.
pub fn sql() -> Grammar {
    grammar(&SQL)
}

/// SQL (Rails).
pub fn sql_rails() -> Grammar {
    grammar(&SQL_RAILS)
}

/// SSH Config.
pub fn ssh_config() -> Grammar {
    grammar(&SSH_CONFIG)
}

/// SSHD Config.
pub fn sshd_config() -> Grammar {
    grammar(&SSHD_CONFIG)
}

/// Strace.
pub fn strace() -> Grammar {
    grammar(&STRACE)
}

/// Stylus.
pub fn stylus() -> Grammar {
    grammar(&STYLUS)
}

/// Svelte.
pub fn svelte() -> Grammar {
    grammar(&SVELTE)
}

/// Swift.
pub fn swift() -> Grammar {
    grammar(&SWIFT)
}

/// syslog.
pub fn syslog() -> Grammar {
    grammar(&SYSLOG)
}

/// SystemVerilog.
pub fn systemverilog() -> Grammar {
    grammar(&SYSTEMVERILOG)
}

/// Tab Separated Values.
pub fn tab_separated_values() -> Grammar {
    grammar(&TAB_SEPARATED_VALUES)
}

/// Tcl.
pub fn tcl() -> Grammar {
    grammar(&TCL)
}

/// Terraform.
pub fn terraform() -> Grammar {
    grammar(&TERRAFORM)
}

/// TeX.
pub fn tex() -> Grammar {
    grammar(&TEX)
}

/// Textile.
pub fn textile() -> Grammar {
    grammar(&TEXTILE)
}

/// Todo.txt.
pub fn todo_txt() -> Grammar {
    grammar(&TODO_TXT)
}

/// TOML.
pub fn toml() -> Grammar {
    grammar(&TOML)
}

/// TypeScriptReact.
pub fn tsx() -> Grammar {
    grammar(&TSX)
}

/// TypeScript.
pub fn typescript() -> Grammar {
    grammar(&TYPESCRIPT)
}

/// Typst.
pub fn typst() -> Grammar {
    grammar(&TYPST)
}

/// Unit Test Report.
pub fn unit_test_report() -> Grammar {
    grammar(&UNIT_TEST_REPORT)
}

/// varlink.
pub fn varlink() -> Grammar {
    grammar(&VARLINK)
}

/// Verilog.
pub fn verilog() -> Grammar {
    grammar(&VERILOG)
}

/// VHDL.
pub fn vhdl() -> Grammar {
    grammar(&VHDL)
}

/// VimL.
pub fn viml() -> Grammar {
    grammar(&VIML)
}

/// Vue Component.
pub fn vue_component() -> Grammar {
    grammar(&VUE_COMPONENT)
}

/// Vyper.
pub fn vyper() -> Grammar {
    grammar(&VYPER)
}

/// WGSL.
pub fn wgsl() -> Grammar {
    grammar(&WGSL)
}

/// x86_64 Assembly.
pub fn x86_64_assembly() -> Grammar {
    grammar(&X86_64_ASSEMBLY)
}

/// XML.
pub fn xml() -> Grammar {
    grammar(&XML)
}

/// YAML.
pub fn yaml() -> Grammar {
    grammar(&YAML)
}

/// Zig.
pub fn zig() -> Grammar {
    grammar(&ZIG)
}

#[rustfmt::skip]
pub(crate) static ACTIONSCRIPT: Syntax = Syntax { names: &["actionscript", "as"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/actionscript.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static ACUCOBOL: Syntax = Syntax { names: &["acucobol"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/acucobol.bin"), embeds: &[&COBOL] };
#[rustfmt::skip]
pub(crate) static ADA: Syntax = Syntax { names: &["ada", "adb", "ads", "gpr"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/ada.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static APACHE_CONF: Syntax = Syntax { names: &["apache conf", "envvars", "htaccess", "htgroups", "htpasswd", ".htaccess", ".htgroups", ".htpasswd"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/apache_conf.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static APPLESCRIPT: Syntax = Syntax { names: &["applescript", "script editor"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/applescript.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static ASCIIDOC_ASCIIDOCTOR: Syntax = Syntax { names: &["asciidoc (asciidoctor)", "adoc", "ad", "asciidoc"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/asciidoc_asciidoctor.bin"), embeds: &[&XML] };
#[rustfmt::skip]
pub(crate) static ASP: Syntax = Syntax { names: &["asp", "asa"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/asp.bin"), embeds: &[&HTML_ASP, &HTML] };
#[rustfmt::skip]
pub(crate) static AUTHORIZED_KEYS: Syntax = Syntax { names: &["authorized keys", "authorized_keys", "pub", "authorized_keys2"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/authorized_keys.bin"), embeds: &[&HELD_SSH_COMMON, &HELD_SSH_CRYPTO, &BASH] };
#[rustfmt::skip]
pub(crate) static AWK: Syntax = Syntax { names: &["awk"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/awk.bin"), embeds: &[&REGULAR_EXPRESSION] };
#[rustfmt::skip]
pub(crate) static BASH: Syntax = Syntax { names: &["bash", "sh", "shell", "zsh", "shellscript", "ash", ".bash_aliases", ".bash_completions", ".bash_functions", ".bash_login", ".bash_logout", ".bash_profile", ".bash_variables", ".bashrc", ".profile", ".textmate_init", ".zlogin", ".zlogout", ".zprofile", ".zshenv", ".zshrc", "PKGBUILD", "ebuild", "eclass"], lines_per_frame: 80, baked: include_bytes!("../syntaxes/bash.bin"), embeds: &[&HELD_COMMANDS_BUILTIN_SHELL_BASH] };
#[rustfmt::skip]
pub(crate) static BATCH: Syntax = Syntax { names: &["batch", "bat", "cmd"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/batch.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static BIBTEX: Syntax = Syntax { names: &["bibtex", "bib"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/bibtex.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static C: Syntax = Syntax { names: &["c", "h"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/c.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static C_SHARP: Syntax = Syntax { names: &["c#", "csharp", "cs", "csx"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/c_sharp.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static CABAL: Syntax = Syntax { names: &["cabal"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/cabal.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static CADDYFILE: Syntax = Syntax { names: &["caddyfile"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/caddyfile.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static CAMLP4: Syntax = Syntax { names: &["camlp4"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/camlp4.bin"), embeds: &[&OCAML] };
#[rustfmt::skip]
pub(crate) static CFML: Syntax = Syntax { names: &["cfml", "cfm", "cfc"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/cfml.bin"), embeds: &[&HELD_CFML_SCRIPT, &SQL, &HTML, &HELD_CFML_SCRIPT_TAGS] };
#[rustfmt::skip]
pub(crate) static CLOJURE: Syntax = Syntax { names: &["clojure", "clj", "cljc", "cljs", "edn"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/clojure.bin"), embeds: &[&REGULAR_EXPRESSION] };
#[rustfmt::skip]
pub(crate) static CMAKE: Syntax = Syntax { names: &["cmake", "CMakeLists.txt"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/cmake.bin"), embeds: &[&REGULAR_EXPRESSION, &HELD_CMAKECOMMANDS] };
#[rustfmt::skip]
pub(crate) static CMAKE_C_HEADER: Syntax = Syntax { names: &["cmake c header", "h.in"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/cmake_c_header.bin"), embeds: &[&C] };
#[rustfmt::skip]
pub(crate) static CMAKE_CPP_HEADER: Syntax = Syntax { names: &["cmake c++ header", "hh.in", "hpp.in", "hxx.in", "h++.in"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/cmake_cpp_header.bin"), embeds: &[&CPP] };
#[rustfmt::skip]
pub(crate) static CMAKECACHE: Syntax = Syntax { names: &["cmakecache", "CMakeCache.txt"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/cmakecache.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static COBOL: Syntax = Syntax { names: &["cobol", "ccp", "scbl", "cbl", "cob", "dds", "wks", "pco"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/cobol.bin"), embeds: &[&SQL, &HTML] };
#[rustfmt::skip]
pub(crate) static COFFEESCRIPT: Syntax = Syntax { names: &["coffeescript", "coffee", "Cakefile", "coffee.erb", "cson"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/coffeescript.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static COMMA_SEPARATED_VALUES: Syntax = Syntax { names: &["comma separated values"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/comma_separated_values.bin"), embeds: &[&SEPARATED_VALUES] };
#[rustfmt::skip]
pub(crate) static COMMAND_HELP: Syntax = Syntax { names: &["command help", "cmd-help", "help"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/command_help.bin"), embeds: &[&MANPAGE] };
#[rustfmt::skip]
pub(crate) static CPP: Syntax = Syntax { names: &["c++", "cpp", "cc", "cp", "cxx", "C", "h", "hh", "hpp", "hxx", "h++", "inl", "ipp"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/cpp.bin"), embeds: &[&C] };
#[rustfmt::skip]
pub(crate) static CPUINFO: Syntax = Syntax { names: &["cpuinfo"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/cpuinfo.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static CRONTAB: Syntax = Syntax { names: &["crontab", "tab", "cron.d"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/crontab.bin"), embeds: &[&HELD_SHELL_UNIX_GENERIC] };
#[rustfmt::skip]
pub(crate) static CRYSTAL: Syntax = Syntax { names: &["crystal", "cr"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/crystal.bin"), embeds: &[&HTML, &SQL, &CSS, &CPP, &C, &JAVASCRIPT, &HELD_SHELL_UNIX_GENERIC] };
#[rustfmt::skip]
pub(crate) static CSS: Syntax = Syntax { names: &["css", "css.erb", "css.liquid"], lines_per_frame: 60, baked: include_bytes!("../syntaxes/css.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static CUE: Syntax = Syntax { names: &["cue"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/cue.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static D: Syntax = Syntax { names: &["d", "di"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/d.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static DART: Syntax = Syntax { names: &["dart"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/dart.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static DEBSOURCES: Syntax = Syntax { names: &["debsources", "sources.list"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/debsources.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static DIFF: Syntax = Syntax { names: &["diff", "patch"], lines_per_frame: 200, baked: include_bytes!("../syntaxes/diff.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static DIR: Syntax = Syntax { names: &["dir"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/dir.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static DOCKERFILE: Syntax = Syntax { names: &["dockerfile", "docker", ".Dockerfile"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/dockerfile.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static DOCKERFILE_WITH_BASH: Syntax = Syntax { names: &["dockerfile (with bash)"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/dockerfile_with_bash.bin"), embeds: &[&JSON, &BASH] };
#[rustfmt::skip]
pub(crate) static DOTENV: Syntax = Syntax { names: &["dotenv", ".env", ".env.dist", ".env.local", ".env.sample", ".env.example", ".env.template", ".env.test", ".env.test.local", ".env.testing", ".env.dev", ".env.development", ".env.development.local", ".env.prod", ".env.production", ".env.production.local", ".env.dusk.local", ".env.staging", ".env.default", ".env.defaults", ".envrc", ".flaskenv", "env", "env.example", "env.sample", "env.template"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/dotenv.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static ELIXIR: Syntax = Syntax { names: &["elixir", "ex", "exs"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/elixir.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static ELM: Syntax = Syntax { names: &["elm"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/elm.bin"), embeds: &[&GLSL] };
#[rustfmt::skip]
pub(crate) static EMAIL: Syntax = Syntax { names: &["email", "eml", "msg", "mbx", "mboxz"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/email.bin"), embeds: &[&HTML, &XML] };
#[rustfmt::skip]
pub(crate) static ERLANG: Syntax = Syntax { names: &["erlang", "erl", "hrl", "Emakefile", "escript"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/erlang.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static F_SHARP: Syntax = Syntax { names: &["f#", "fsharp", "fs", "fsi", "fsx"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/f_sharp.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static FISH: Syntax = Syntax { names: &["fish"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/fish.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static FORTRAN_FIXED_FORM: Syntax = Syntax { names: &["fortran (fixed form)", "f", "f77", "for", "fpp"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/fortran_fixed_form.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static FORTRAN_MODERN: Syntax = Syntax { names: &["fortran (modern)", "f90", "f95", "f03", "f08"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/fortran_modern.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static FORTRAN_NAMELIST: Syntax = Syntax { names: &["fortran namelist", "namelist"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/fortran_namelist.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static FSTAB: Syntax = Syntax { names: &["fstab", "crypttab", "mtab"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/fstab.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static GDSCRIPT_GODOT_ENGINE: Syntax = Syntax { names: &["gdscript (godot engine)", "gd"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/gdscript_godot_engine.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static GIT_ATTRIBUTES: Syntax = Syntax { names: &["git attributes", "attributes", "gitattributes", ".gitattributes"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/git_attributes.bin"), embeds: &[&HELD_GIT_COMMON] };
#[rustfmt::skip]
pub(crate) static GIT_COMMIT: Syntax = Syntax { names: &["git commit", "COMMIT_EDITMSG", "MERGE_MSG", "TAG_EDITMSG"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/git_commit.bin"), embeds: &[&HELD_GIT_COMMON, &DIFF] };
#[rustfmt::skip]
pub(crate) static GIT_CONFIG: Syntax = Syntax { names: &["git config", "gitconfig", ".gitconfig", ".gitmodules"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/git_config.bin"), embeds: &[&HELD_GIT_COMMON, &HELD_SHELL_UNIX_GENERIC] };
#[rustfmt::skip]
pub(crate) static GIT_IGNORE: Syntax = Syntax { names: &["git ignore", "exclude", "gitignore", ".gitignore"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/git_ignore.bin"), embeds: &[&HELD_GIT_COMMON] };
#[rustfmt::skip]
pub(crate) static GIT_LINK: Syntax = Syntax { names: &["git link", ".git"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/git_link.bin"), embeds: &[&HELD_GIT_COMMON] };
#[rustfmt::skip]
pub(crate) static GIT_LOG: Syntax = Syntax { names: &["git log", "gitlog"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/git_log.bin"), embeds: &[&HELD_GIT_COMMON, &GIT_COMMIT] };
#[rustfmt::skip]
pub(crate) static GIT_MAILMAP: Syntax = Syntax { names: &["git mailmap", ".mailmap", "mailmap"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/git_mailmap.bin"), embeds: &[&HELD_GIT_COMMON] };
#[rustfmt::skip]
pub(crate) static GIT_REBASE_TODO: Syntax = Syntax { names: &["git rebase todo", "git-rebase-todo"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/git_rebase_todo.bin"), embeds: &[&HELD_GIT_COMMON] };
#[rustfmt::skip]
pub(crate) static GLSL: Syntax = Syntax { names: &["glsl", "vs", "fs", "gs", "vsh", "fsh", "gsh", "vshader", "fshader", "gshader", "vert", "frag", "geom", "tesc", "tese", "comp", "mesh", "task", "rgen", "rint", "rahit", "rchit", "rmiss", "rcall"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/glsl.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static GNUPLOT: Syntax = Syntax { names: &["gnuplot", "gp", "gpl", "gnu", "plot", "plt"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/gnuplot.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static GO: Syntax = Syntax { names: &["go", "golang"], lines_per_frame: 40, baked: include_bytes!("../syntaxes/go.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static GOMOD: Syntax = Syntax { names: &["gomod", "go.mod", "go.work"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/gomod.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static GOSUM: Syntax = Syntax { names: &["gosum", "go.sum"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/gosum.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static GRAPHQL: Syntax = Syntax { names: &["graphql", "graphqls", "gql"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/graphql.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static GRAPHVIZ_DOT: Syntax = Syntax { names: &["graphviz (dot)", "dot", "gv"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/graphviz_dot.bin"), embeds: &[&HTML] };
#[rustfmt::skip]
pub(crate) static GROFF_TROFF: Syntax = Syntax { names: &["groff/troff", "groff", "troff", "1", "2", "3", "4", "5", "6", "7", "8", "9"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/groff_troff.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static GROOVY: Syntax = Syntax { names: &["groovy", "gvy", "gradle", "Jenkinsfile"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/groovy.bin"), embeds: &[&HELD_JAVADOC] };
#[rustfmt::skip]
pub(crate) static GROUP: Syntax = Syntax { names: &["group"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/group.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static HASKELL: Syntax = Syntax { names: &["haskell", "hs"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/haskell.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static HELD_CFML_SCRIPT: Syntax = Syntax { names: &["cfml script"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/held_cfml_script.bin"), embeds: &[&CFML, &HTML, &SQL] };
#[rustfmt::skip]
pub(crate) static HELD_CFML_SCRIPT_TAGS: Syntax = Syntax { names: &["cfml script (tags)"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/held_cfml_script_tags.bin"), embeds: &[&CFML, &HTML, &SQL] };
#[rustfmt::skip]
pub(crate) static HELD_CMAKECOMMANDS: Syntax = Syntax { names: &["cmakecommands"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/held_cmakecommands.bin"), embeds: &[&CMAKE] };
#[rustfmt::skip]
pub(crate) static HELD_COMMANDS_BUILTIN_SHELL_BASH: Syntax = Syntax { names: &["commands-builtin-shell-bash"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/held_commands_builtin_shell_bash.bin"), embeds: &[&BASH] };
#[rustfmt::skip]
pub(crate) static HELD_GIT_COMMON: Syntax = Syntax { names: &["git common"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/held_git_common.bin"), embeds: &[&GIT_CONFIG] };
#[rustfmt::skip]
pub(crate) static HELD_JAVADOC: Syntax = Syntax { names: &["javadoc"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/held_javadoc.bin"), embeds: &[&HTML] };
#[rustfmt::skip]
pub(crate) static HELD_PHP_SOURCE: Syntax = Syntax { names: &["php source"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/held_php_source.bin"), embeds: &[&HTML, &XML, &SQL, &JAVASCRIPT, &JSON, &CSS, &HELD_REGULAR_EXPRESSIONS_PHP] };
#[rustfmt::skip]
pub(crate) static HELD_PLAIN_TEXT: Syntax = Syntax { names: &["plain text", "txt"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/held_plain_text.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static HELD_REGULAR_EXPRESSIONS_JAVASCRIPT: Syntax = Syntax { names: &["regular expressions (javascript)"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/held_regular_expressions_javascript.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static HELD_REGULAR_EXPRESSIONS_PHP: Syntax = Syntax { names: &["regular expressions (php)"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/held_regular_expressions_php.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static HELD_REGULAR_EXPRESSIONS_PYTHON: Syntax = Syntax { names: &["regular expressions (python)"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/held_regular_expressions_python.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static HELD_RUST: Syntax = Syntax { names: &["rust", "rs"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/held_rust.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static HELD_SHELL_UNIX_GENERIC: Syntax = Syntax { names: &["shell-unix-generic"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/held_shell_unix_generic.bin"), embeds: &[&BASH] };
#[rustfmt::skip]
pub(crate) static HELD_SSH_COMMON: Syntax = Syntax { names: &["ssh common"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/held_ssh_common.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static HELD_SSH_CRYPTO: Syntax = Syntax { names: &["ssh crypto"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/held_ssh_crypto.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static HIGHLIGHT_NON_PRINTABLES: Syntax = Syntax { names: &["highlight non-printables", "show-nonprintable"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/highlight_non_printables.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static HTML: Syntax = Syntax { names: &["html", "htm", "shtml", "xhtml"], lines_per_frame: 40, baked: include_bytes!("../syntaxes/html.bin"), embeds: &[&JAVASCRIPT, &CSS] };
#[rustfmt::skip]
pub(crate) static HTML_ASP: Syntax = Syntax { names: &["html (asp)", "asp"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/html_asp.bin"), embeds: &[&HTML, &ASP] };
#[rustfmt::skip]
pub(crate) static HTML_EEX: Syntax = Syntax { names: &["html (eex)", "html.eex", "html.leex"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/html_eex.bin"), embeds: &[&ELIXIR, &HTML] };
#[rustfmt::skip]
pub(crate) static HTML_ERLANG: Syntax = Syntax { names: &["html (erlang)", "yaws"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/html_erlang.bin"), embeds: &[&HTML, &ERLANG] };
#[rustfmt::skip]
pub(crate) static HTML_JINJA2: Syntax = Syntax { names: &["html (jinja2)", "htm.j2", "html.j2", "xhtml.j2", "xml.j2"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/html_jinja2.bin"), embeds: &[&JINJA2, &HTML] };
#[rustfmt::skip]
pub(crate) static HTML_RAILS: Syntax = Syntax { names: &["html (rails)", "rails", "rhtml", "erb", "html.erb"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/html_rails.bin"), embeds: &[&RUBY_ON_RAILS, &HTML] };
#[rustfmt::skip]
pub(crate) static HTML_TCL: Syntax = Syntax { names: &["html (tcl)", "adp"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/html_tcl.bin"), embeds: &[&TCL, &HTML] };
#[rustfmt::skip]
pub(crate) static HTML_TWIG: Syntax = Syntax { names: &["html (twig)", "twig", "html.twig"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/html_twig.bin"), embeds: &[&CSS, &JAVASCRIPT, &PYTHON, &RUBY] };
#[rustfmt::skip]
pub(crate) static HTTP_REQUEST_AND_RESPONSE: Syntax = Syntax { names: &["http request and response", "http"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/http_request_and_response.bin"), embeds: &[&CSS, &HTML, &JAVASCRIPT, &JSON, &HELD_PLAIN_TEXT, &XML] };
#[rustfmt::skip]
pub(crate) static IDRIS: Syntax = Syntax { names: &["idris", "idr"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/idris.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static INI: Syntax = Syntax { names: &["ini", "inf", "reg", "lng", "cfg", "desktop", "url", ".editorconfig", ".coveragerc", ".pylintrc", ".gitlint", ".hgrc", "hgrc"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/ini.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static JAVA: Syntax = Syntax { names: &["java", "bsh"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/java.bin"), embeds: &[&HELD_JAVADOC] };
#[rustfmt::skip]
pub(crate) static JAVA_PROPERTIES: Syntax = Syntax { names: &["java properties", "properties"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/java_properties.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static JAVA_SERVER_PAGE_JSP: Syntax = Syntax { names: &["java server page (jsp)", "jsp"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/java_server_page_jsp.bin"), embeds: &[&JAVA, &HTML] };
#[rustfmt::skip]
pub(crate) static JAVASCRIPT: Syntax = Syntax { names: &["javascript", "js", "node", "htc"], lines_per_frame: 25, baked: include_bytes!("../syntaxes/javascript.bin"), embeds: &[&HELD_REGULAR_EXPRESSIONS_JAVASCRIPT] };
#[rustfmt::skip]
pub(crate) static JAVASCRIPT_RAILS: Syntax = Syntax { names: &["javascript (rails)", "js.erb"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/javascript_rails.bin"), embeds: &[&RUBY_ON_RAILS, &JAVASCRIPT] };
#[rustfmt::skip]
pub(crate) static JCL: Syntax = Syntax { names: &["jcl"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/jcl.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static JINJA2: Syntax = Syntax { names: &["jinja2", "j2", "jinja"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/jinja2.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static JQ: Syntax = Syntax { names: &["jq"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/jq.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static JSON: Syntax = Syntax { names: &["json", "jsonc", "json5", "sublime-settings", "sublime-menu", "sublime-keymap", "sublime-mousemap", "sublime-theme", "sublime-build", "sublime-project", "sublime-completions", "sublime-commands", "sublime-macro", "sublime-color-scheme", "ipynb", "Pipfile.lock"], lines_per_frame: 400, baked: include_bytes!("../syntaxes/json.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static JSONNET: Syntax = Syntax { names: &["jsonnet", "libsonnet", "libjsonnet"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/jsonnet.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static JULIA: Syntax = Syntax { names: &["julia", "jl"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/julia.bin"), embeds: &[&HELD_REGULAR_EXPRESSIONS_PYTHON] };
#[rustfmt::skip]
pub(crate) static KNOWN_HOSTS: Syntax = Syntax { names: &["known hosts", "known_hosts", "known_hosts.old"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/known_hosts.bin"), embeds: &[&HELD_SSH_COMMON, &HELD_SSH_CRYPTO] };
#[rustfmt::skip]
pub(crate) static KOTLIN: Syntax = Syntax { names: &["kotlin", "kt", "kts"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/kotlin.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static LATEX: Syntax = Syntax { names: &["latex", "tex", "ltx"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/latex.bin"), embeds: &[&C, &CPP, &DIFF, &GO, &HASKELL, &HTML, &JAVA, &JAVASCRIPT, &JSON, &LISP, &LUA, &OBJECTIVE_C, &OBJECTIVE_CPP, &PERL, &HELD_PHP_SOURCE, &PYTHON, &R, &RUBY, &HELD_SHELL_UNIX_GENERIC, &SQL, &XML, &YAML, &TEX] };
#[rustfmt::skip]
pub(crate) static LATEX_LOG: Syntax = Syntax { names: &["latex log"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/latex_log.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static LEAN_4: Syntax = Syntax { names: &["lean 4", "lean"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/lean_4.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static LESS: Syntax = Syntax { names: &["less", "css.less"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/less.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static LISP: Syntax = Syntax { names: &["lisp", "cl", "clisp", "l", "mud", "el", "scm", "ss", "lsp", "fasl", "sld"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/lisp.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static LITERATE_HASKELL: Syntax = Syntax { names: &["literate haskell", "lhs"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/literate_haskell.bin"), embeds: &[&HASKELL, &LATEX] };
#[rustfmt::skip]
pub(crate) static LIVESCRIPT: Syntax = Syntax { names: &["livescript", "ls", "Slakefile", "ls.erb"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/livescript.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static LLVM: Syntax = Syntax { names: &["llvm", "ll"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/llvm.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static LOG: Syntax = Syntax { names: &["log"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/log.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static LUA: Syntax = Syntax { names: &["lua"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/lua.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static MAKEFILE: Syntax = Syntax { names: &["makefile", "make", "GNUmakefile", "makefile.am", "makefile.in", "OCamlMakefile", "mak", "mk"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/makefile.bin"), embeds: &[&HELD_SHELL_UNIX_GENERIC] };
#[rustfmt::skip]
pub(crate) static MANPAGE: Syntax = Syntax { names: &["manpage", "man"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/manpage.bin"), embeds: &[&C] };
#[rustfmt::skip]
pub(crate) static MARKDOWN: Syntax = Syntax { names: &["markdown", "md", "mdown", "markdn"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/markdown.bin"), embeds: &[&HTML, &XML, &SQL, &PYTHON, &PUPPET, &TYPESCRIPT, &GRAPHVIZ_DOT, &JAVASCRIPT, &JSON, &JAVA, &C_SHARP, &HELD_RUST, &BASH, &HELD_PHP_SOURCE, &PHP, &R, &GO, &RUBY, &OBJECTIVE_C, &OBJECTIVE_CPP, &C, &CPP, &REGULAR_EXPRESSION] };
#[rustfmt::skip]
pub(crate) static MATLAB: Syntax = Syntax { names: &["matlab"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/matlab.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static MEDIAWIKI: Syntax = Syntax { names: &["mediawiki", "wikipedia", "wiki"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/mediawiki.bin"), embeds: &[&PYTHON, &CPP, &CLOJURE, &CSS, &D, &ERLANG, &GO, &HASKELL, &JAVA, &GROOVY, &LATEX, &INI, &LISP, &LUA, &MAKEFILE, &MATLAB, &OBJECTIVE_C, &OCAML, &PASCAL, &PERL, &HELD_PHP_SOURCE, &R, &JAVASCRIPT, &RUBY_ON_RAILS, &RUBY, &SCALA, &HELD_SHELL_UNIX_GENERIC, &SQL, &TCL, &XML, &YAML, &HTML, &C, &ACTIONSCRIPT, &APPLESCRIPT, &ASP, &BATCH, &C_SHARP, &TEX] };
#[rustfmt::skip]
pub(crate) static MEMINFO: Syntax = Syntax { names: &["meminfo"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/meminfo.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static MULTIMARKDOWN: Syntax = Syntax { names: &["multimarkdown"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/multimarkdown.bin"), embeds: &[&MARKDOWN] };
#[rustfmt::skip]
pub(crate) static NANT_BUILD_FILE: Syntax = Syntax { names: &["nant build file", "build"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/nant_build_file.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static NGINX: Syntax = Syntax { names: &["nginx", "conf.erb", "conf", "nginx.conf", "mime.types", "fastcgi_params", "scgi_params", "uwsgi_params"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/nginx.bin"), embeds: &[&LUA] };
#[rustfmt::skip]
pub(crate) static NIM: Syntax = Syntax { names: &["nim", "nims", "nimble"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/nim.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static NINJA: Syntax = Syntax { names: &["ninja"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/ninja.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static NIX: Syntax = Syntax { names: &["nix"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/nix.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static NSIS: Syntax = Syntax { names: &["nsis", "nsi", "nsh", "bnsi", "bnsh", "nsdinc"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/nsis.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static OBJECTIVE_C: Syntax = Syntax { names: &["objective-c", "objc", "m", "h"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/objective_c.bin"), embeds: &[&C] };
#[rustfmt::skip]
pub(crate) static OBJECTIVE_CPP: Syntax = Syntax { names: &["objective-c++", "objc++", "objcpp", "mm", "M", "h"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/objective_cpp.bin"), embeds: &[&OBJECTIVE_C, &CPP, &C] };
#[rustfmt::skip]
pub(crate) static OCAML: Syntax = Syntax { names: &["ocaml", "ml", "mli"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/ocaml.bin"), embeds: &[&CAMLP4] };
#[rustfmt::skip]
pub(crate) static OCAMLLEX: Syntax = Syntax { names: &["ocamllex", "mll"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/ocamllex.bin"), embeds: &[&OCAML] };
#[rustfmt::skip]
pub(crate) static OCAMLYACC: Syntax = Syntax { names: &["ocamlyacc", "mly"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/ocamlyacc.bin"), embeds: &[&OCAML] };
#[rustfmt::skip]
pub(crate) static ODIN: Syntax = Syntax { names: &["odin"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/odin.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static OPENCOBOL: Syntax = Syntax { names: &["opencobol"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/opencobol.bin"), embeds: &[&COBOL] };
#[rustfmt::skip]
pub(crate) static ORGMODE: Syntax = Syntax { names: &["orgmode", "org"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/orgmode.bin"), embeds: &[&LISP, &HELD_SHELL_UNIX_GENERIC, &LATEX, &HTML, &PYTHON, &RUBY] };
#[rustfmt::skip]
pub(crate) static PASCAL: Syntax = Syntax { names: &["pascal", "pas", "p", "dpr"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/pascal.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static PASSWD: Syntax = Syntax { names: &["passwd"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/passwd.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static PERL: Syntax = Syntax { names: &["perl", "pl", "pc", "pm", "pmc", "pod", "t"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/perl.bin"), embeds: &[&CSS, &HTML, &JAVASCRIPT, &JSON, &SQL, &XML, &REGULAR_EXPRESSION] };
#[rustfmt::skip]
pub(crate) static PHP: Syntax = Syntax { names: &["php", "php3", "php4", "php5", "php7", "phps", "phpt", "phtml"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/php.bin"), embeds: &[&HELD_PHP_SOURCE, &HTML] };
#[rustfmt::skip]
pub(crate) static PIPE_SEPARATED_VALUES: Syntax = Syntax { names: &["pipe separated values"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/pipe_separated_values.bin"), embeds: &[&SEPARATED_VALUES] };
#[rustfmt::skip]
pub(crate) static PRIVATE_KEY: Syntax = Syntax { names: &["private key"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/private_key.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static PROTOCOL_BUFFER: Syntax = Syntax { names: &["protocol buffer", "proto", "protobuf", "protodevel"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/protocol_buffer.bin"), embeds: &[&PROTOCOL_BUFFER_TEXT] };
#[rustfmt::skip]
pub(crate) static PROTOCOL_BUFFER_TEXT: Syntax = Syntax { names: &["protocol buffer (text)", "pb.txt", "proto.text", "textpb", "pbtxt", "prototxt", "textproto"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/protocol_buffer_text.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static PUPPET: Syntax = Syntax { names: &["puppet", "pp", "epp"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/puppet.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static PURESCRIPT: Syntax = Syntax { names: &["purescript", "purs"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/purescript.bin"), embeds: &[&JAVASCRIPT] };
#[rustfmt::skip]
pub(crate) static PYTHON: Syntax = Syntax { names: &["python", "py", "python3", "py3", "pyw", "pyi", "pyx", "pyx.in", "pxd", "pxd.in", "pxi", "pxi.in", "rpy", "cpy", "SConstruct", "SConscript", "gyp", "gypi", "Snakefile", "vpy", "wscript", "bazel", "bzl"], lines_per_frame: 35, baked: include_bytes!("../syntaxes/python.bin"), embeds: &[&HELD_REGULAR_EXPRESSIONS_PYTHON, &SQL] };
#[rustfmt::skip]
pub(crate) static QML: Syntax = Syntax { names: &["qml", "qmlproject"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/qml.bin"), embeds: &[&JAVASCRIPT] };
#[rustfmt::skip]
pub(crate) static R: Syntax = Syntax { names: &["r", "Rprofile"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/r.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static R_CONSOLE: Syntax = Syntax { names: &["r console"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/r_console.bin"), embeds: &[&R] };
#[rustfmt::skip]
pub(crate) static RACKET: Syntax = Syntax { names: &["racket", "rkt"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/racket.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static RD_R_DOCUMENTATION: Syntax = Syntax { names: &["rd (r documentation)", "rd"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/rd_r_documentation.bin"), embeds: &[&LATEX, &R] };
#[rustfmt::skip]
pub(crate) static REGO: Syntax = Syntax { names: &["rego"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/rego.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static REGULAR_EXPRESSION: Syntax = Syntax { names: &["regular expression", "re"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/regular_expression.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static REQUIREMENTS_TXT: Syntax = Syntax { names: &["requirements.txt", "requirements.in", "pip"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/requirements_txt.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static RESOLV: Syntax = Syntax { names: &["resolv", "resolv.conf"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/resolv.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static RESTRUCTUREDTEXT: Syntax = Syntax { names: &["restructuredtext", "rst", "rest"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/restructuredtext.bin"), embeds: &[&HTML] };
#[rustfmt::skip]
pub(crate) static ROBOT_FRAMEWORK: Syntax = Syntax { names: &["robot framework", "robot", "resource"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/robot_framework.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static RUBY: Syntax = Syntax { names: &["ruby", "rb", "Appfile", "Appraisals", "Berksfile", "Brewfile", "capfile", "cgi", "Cheffile", "config.ru", "Deliverfile", "Fastfile", "fcgi", "Gemfile", "gemspec", "Guardfile", "irbrc", "jbuilder", "Podfile", "podspec", "prawn", "rabl", "rake", "Rakefile", "Rantfile", "rbx", "rjs", "ruby.rail", "Scanfile", "simplecov", "Snapfile", "thor", "Thorfile", "Vagrantfile"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/ruby.bin"), embeds: &[&HTML, &CSS, &JAVASCRIPT, &HELD_SHELL_UNIX_GENERIC, &SQL] };
#[rustfmt::skip]
pub(crate) static RUBY_HAML: Syntax = Syntax { names: &["ruby haml", "haml", "sass"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/ruby_haml.bin"), embeds: &[&RUBY_ON_RAILS] };
#[rustfmt::skip]
pub(crate) static RUBY_ON_RAILS: Syntax = Syntax { names: &["ruby on rails", "rxml", "builder"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/ruby_on_rails.bin"), embeds: &[&RUBY] };
#[rustfmt::skip]
pub(crate) static RUBY_SLIM: Syntax = Syntax { names: &["ruby slim", "slim", "skim"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/ruby_slim.bin"), embeds: &[&RUBY_ON_RAILS, &RUBY, &JAVASCRIPT, &HTML, &YAML, &COFFEESCRIPT, &MARKDOWN, &CSS, &SASS, &SCSS, &LESS] };
#[rustfmt::skip]
pub(crate) static SASS: Syntax = Syntax { names: &["sass"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/sass.bin"), embeds: &[&YAML] };
#[rustfmt::skip]
pub(crate) static SCALA: Syntax = Syntax { names: &["scala", "sbt", "sc"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/scala.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static SCSS: Syntax = Syntax { names: &["scss"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/scss.bin"), embeds: &[&SASS] };
#[rustfmt::skip]
pub(crate) static SEMI_COLON_SEPARATED_VALUES: Syntax = Syntax { names: &["semi-colon separated values"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/semi_colon_separated_values.bin"), embeds: &[&SEPARATED_VALUES] };
#[rustfmt::skip]
pub(crate) static SEPARATED_VALUES: Syntax = Syntax { names: &["separated values", "csv"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/separated_values.bin"), embeds: &[&COMMA_SEPARATED_VALUES, &SEMI_COLON_SEPARATED_VALUES, &TAB_SEPARATED_VALUES, &PIPE_SEPARATED_VALUES] };
#[rustfmt::skip]
pub(crate) static SML: Syntax = Syntax { names: &["sml", "cm", "sig"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/sml.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static SOLIDITY: Syntax = Syntax { names: &["solidity", "sol"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/solidity.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static SQL: Syntax = Syntax { names: &["sql", "ddl", "dml"], lines_per_frame: 50, baked: include_bytes!("../syntaxes/sql.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static SQL_RAILS: Syntax = Syntax { names: &["sql (rails)", "erbsql", "sql.erb"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/sql_rails.bin"), embeds: &[&RUBY_ON_RAILS, &SQL] };
#[rustfmt::skip]
pub(crate) static SSH_CONFIG: Syntax = Syntax { names: &["ssh config", "ssh_config"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/ssh_config.bin"), embeds: &[&HELD_SSH_COMMON, &HELD_SHELL_UNIX_GENERIC, &HELD_SSH_CRYPTO] };
#[rustfmt::skip]
pub(crate) static SSHD_CONFIG: Syntax = Syntax { names: &["sshd config", "sshd_config"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/sshd_config.bin"), embeds: &[&HELD_SSH_COMMON, &HELD_SHELL_UNIX_GENERIC, &HELD_SSH_CRYPTO] };
#[rustfmt::skip]
pub(crate) static STRACE: Syntax = Syntax { names: &["strace"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/strace.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static STYLUS: Syntax = Syntax { names: &["stylus", "styl"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/stylus.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static SVELTE: Syntax = Syntax { names: &["svelte", "svlt"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/svelte.bin"), embeds: &[&JAVASCRIPT, &TYPESCRIPT, &HELD_PLAIN_TEXT, &COFFEESCRIPT, &LIVESCRIPT, &CSS, &SCSS, &STYLUS, &SASS, &LESS] };
#[rustfmt::skip]
pub(crate) static SWIFT: Syntax = Syntax { names: &["swift"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/swift.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static SYSLOG: Syntax = Syntax { names: &["syslog"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/syslog.bin"), embeds: &[&LOG, &BASH] };
#[rustfmt::skip]
pub(crate) static SYSTEMVERILOG: Syntax = Syntax { names: &["systemverilog", "sv", "v", "svh", "vh"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/systemverilog.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static TAB_SEPARATED_VALUES: Syntax = Syntax { names: &["tab separated values", "tsv"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/tab_separated_values.bin"), embeds: &[&SEPARATED_VALUES] };
#[rustfmt::skip]
pub(crate) static TCL: Syntax = Syntax { names: &["tcl"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/tcl.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static TERRAFORM: Syntax = Syntax { names: &["terraform", "tf", "tfvars", "hcl"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/terraform.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static TEX: Syntax = Syntax { names: &["tex", "sty", "cls"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/tex.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static TEXTILE: Syntax = Syntax { names: &["textile"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/textile.bin"), embeds: &[&HTML] };
#[rustfmt::skip]
pub(crate) static TODO_TXT: Syntax = Syntax { names: &["todo.txt", "done.txt"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/todo_txt.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static TOML: Syntax = Syntax { names: &["toml", "tml", "Cargo.lock", "Gopkg.lock", "Pipfile", "pdm.lock", "poetry.lock", "uv.lock"], lines_per_frame: 400, baked: include_bytes!("../syntaxes/toml.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static TSX: Syntax = Syntax { names: &["tsx"], lines_per_frame: 25, baked: include_bytes!("../syntaxes/tsx.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static TYPESCRIPT: Syntax = Syntax { names: &["typescript", "ts", "mts", "cts"], lines_per_frame: 25, baked: include_bytes!("../syntaxes/typescript.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static TYPST: Syntax = Syntax { names: &["typst", "typ"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/typst.bin"), embeds: &[&ACTIONSCRIPT, &APPLESCRIPT, &C, &CLOJURE, &CPP, &C_SHARP, &CSS, &DIFF, &BATCH, &ERLANG, &GO, &GRAPHVIZ_DOT, &HASKELL, &HTML, &PHP, &JAVA, &JAVASCRIPT, &JSON, &JAVA_SERVER_PAGE_JSP, &HELD_PLAIN_TEXT, &LATEX, &LISP, &LUA, &MAKEFILE, &MATLAB, &OBJECTIVE_C, &OBJECTIVE_CPP, &OCAML, &PERL, &HELD_PHP_SOURCE, &PYTHON, &REGULAR_EXPRESSION, &R, &RUBY, &HELD_RUST, &SCALA, &BASH, &SQL, &TSX, &TYPESCRIPT, &XML, &YAML, &HELD_REGULAR_EXPRESSIONS_JAVASCRIPT] };
#[rustfmt::skip]
pub(crate) static UNIT_TEST_REPORT: Syntax = Syntax { names: &["unit test report"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/unit_test_report.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static VARLINK: Syntax = Syntax { names: &["varlink"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/varlink.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static VERILOG: Syntax = Syntax { names: &["verilog", "v"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/verilog.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static VHDL: Syntax = Syntax { names: &["vhdl", "vhd", "vho", "vht"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/vhdl.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static VIML: Syntax = Syntax { names: &["viml", "vim", "vimrc", "gvimrc", ".vimrc", ".gvimrc", ".exrc", ".nvimrc", "_vimrc", "_gvimrc", "_exrc"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/viml.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static VUE_COMPONENT: Syntax = Syntax { names: &["vue component", "vue"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/vue_component.bin"), embeds: &[&JAVASCRIPT, &COFFEESCRIPT, &LIVESCRIPT, &TYPESCRIPT, &CSS, &SASS, &HELD_PLAIN_TEXT, &LESS, &SCSS, &STYLUS] };
#[rustfmt::skip]
pub(crate) static VYPER: Syntax = Syntax { names: &["vyper", "vy"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/vyper.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static WGSL: Syntax = Syntax { names: &["wgsl"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/wgsl.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static X86_64_ASSEMBLY: Syntax = Syntax { names: &["x86_64 assembly", "yasm", "nasm", "asm", "inc", "mac"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/x86_64_assembly.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static XML: Syntax = Syntax { names: &["xml", "xsd", "xslt", "tld", "dtml", "rng", "rss", "opml", "svg", "xaml"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/xml.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static YAML: Syntax = Syntax { names: &["yaml", "yml", "sublime-syntax"], lines_per_frame: 12, baked: include_bytes!("../syntaxes/yaml.bin"), embeds: &[] };
#[rustfmt::skip]
pub(crate) static ZIG: Syntax = Syntax { names: &["zig", "zon"], lines_per_frame: 10, baked: include_bytes!("../syntaxes/zig.bin"), embeds: &[] };
