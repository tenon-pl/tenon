//! The loop of `tenon repl` driven by lines given in advance, and its line editor's completion.

use crate::interp::session::Session;
use crate::shell::{Input, Lines, session_loop};

/// The inputs in order, then the end; the names `Tab` would complete after each item.
struct Given {
    inputs: std::vec::IntoIter<Input>,
    prompts: Vec<String>,
    names: Vec<Vec<String>>,
}

impl Lines for Given {
    fn read(&mut self, prompt: &str) -> Input {
        self.prompts.push(prompt.to_string());
        self.inputs.next().unwrap_or(Input::End)
    }

    fn names(&mut self, names: &dyn Fn() -> Vec<String>) {
        self.names.push(names());
    }
}

fn line(l: &str) -> Input {
    Input::Line(l.to_string())
}

/// Stdout and stderr of the loop over `inputs`, and the input it read.
fn drive(inputs: Vec<Input>) -> (String, String, Given) {
    let mut s = Session::new(vec![crate::tenon_std::library(), super::table::library()]).unwrap();
    s.feed("(def @junction (apply step x) (step x))\n(def (inc n:num) n + 1)").unwrap();
    let mut given = Given { inputs: inputs.into_iter(), prompts: Vec::new(), names: Vec::new() };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    session_loop(&mut s, &mut given, &mut out, &mut err);
    (String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap(), given)
}

#[test]
fn items_and_commands() {
    let (out, err, given) = drive(vec![line("20"), line("inc"), line("(def (dbl n:num)"), line("  n * 2)"), line(":t dbl"), line("dbl"), line(":nosuch"), line("3 |>")]);
    assert_eq!(out, "20\n21\nnum->num\n42\n");
    assert_eq!(err, "unknown command or missing argument: :nosuch; :help lists the commands\n");
    assert_eq!(given.prompts, ["> ", "> ", "> ", "  .. ", "> ", "> ", "> ", "> ", "  .. "], "a line ending in |> continues");
    assert!(given.names.last().unwrap().contains(&"dbl".to_string()), "Tab completes a name defined since");
}

#[test]
fn a_raw_string_goes_on_until_its_closing_quotes() {
    let lines = ["x = \"\"\"", "  :q", "", "  # a |>", "  \"\"\"", "x", ":{", "y = \"\"\"", ":}", "\"\"\"", "y", ":}"];
    let (out, err, given) = drive(lines.map(line).into());
    assert_eq!(err, "");
    assert_eq!(given.prompts, ["> ", "  .. ", "  .. ", "  .. ", "  .. ", "> ", "> ", "  .. ", "  .. ", "  .. ", "  .. ", "  .. ", "> "]);
    assert_eq!(out, "\":q\\n\\n# a |>\"\n\":}\"\n");
}

#[test]
fn ctrl_c_at_the_prompt_drops_the_input_under_way() {
    let (out, err, given) = drive(vec![line("(inc"), Input::Cancel, line("5"), line(":{"), line("6"), Input::Cancel, line("7 |> inc"), line(":{"), line("8"), line("|> inc"), line(":}")]);
    assert_eq!((out.as_str(), err.as_str()), ("5\n8\n9\n", ""));
    assert_eq!(given.prompts, ["> ", "  .. ", "> ", "> ", "  .. ", "  .. ", "> ", "> ", "  .. ", "  .. ", "  .. ", "> "]);
}

#[test]
fn an_item_defines_a_name_again_and_a_block_defines_it_once() {
    let again = ["k = 1", "k", "k = 10", "k", "(def (f n:num) n + k)", "(def (f n:num) n + k + 1)", "(f 1)", "(def @inline (f2 n:num) n)", "(def @inline (f2 n:num) n + 5)", "(f2 1)", "g:num->num = inc", "g:num->num = (id + 5)", "(g 1)"];
    let (out, err, _) = drive(again.map(line).into());
    assert_eq!((out.as_str(), err.as_str()), ("1\n10\n12\n6\n6\n", ""));
    let block = ["k = 1", ":{", "k = 2", "(print k)", "k = 3", ":}", "k", ":{", "k = 4", "1 |> k = k + 1", ":}", "k", ":{", "(def (f) 1)", "(def (f) 2)", ":}", "f"];
    let (out, err, _) = drive(block.map(line).into());
    assert_eq!(out, "1\n1\n5\n", "a block that fails leaves nothing");
    assert_eq!(err, "<repl>:3:1: k is already defined at <repl>:1:1: a source text defines a name once\n<repl>:2:1: f is already defined at <repl>:1:1: a source text defines a name once\n<repl>:1:1: unknown name f\n", "lines counted from the start of the block");
}

#[test]
fn the_end_of_input_or_q_ends_the_loop() {
    let (out, _, given) = drive(vec![line("(inc"), Input::End, line("3")]);
    assert_eq!(out, "");
    assert_eq!(given.inputs.len(), 1);
    let (out, _, given) = drive(vec![line("2"), line(":q"), line("3")]);
    assert_eq!(out, "2\n");
    assert_eq!(given.inputs.len(), 1);
}

#[test]
fn quit_ends_the_loop_as_q_does() {
    let (out, err, given) = drive(vec![line(":quit"), line("3")]);
    assert_eq!((out.as_str(), err.as_str(), given.inputs.len()), ("", "", 1));
}

#[test]
fn times_are_written_after_items_and_loads_only() {
    let (out, err, _) = drive([":set time on", "1", ":t inc", ":load std.f64", ":set time off", "2"].map(line).into());
    assert_eq!(err, "");
    let digits: String = out.chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect();
    assert_eq!(digits, "0\ntime: 0.0000s\nnum->num\ntime: 0.0000s\n0\n");
}

#[test]
fn an_item_a_replayed_file_does_not_finish_is_dropped() {
    let file = std::env::temp_dir().join(format!("tenon-unfinished-{}.txt", std::process::id()));
    std::fs::write(&file, "1\n(inc").unwrap();
    let (out, err, _) = drive(vec![line(&format!(":replay {}", file.to_str().unwrap())), line("inc")]);
    assert_eq!((out.as_str(), err.as_str()), ("> 1\n1\n> (inc\n2\n", ""));
    std::fs::remove_file(&file).unwrap();
}

#[test]
fn save_writes_the_items_read_and_replays_alike() {
    let module = format!("tenon_save_{}", std::process::id());
    let dir = std::env::current_dir().unwrap().join(&module);
    std::fs::create_dir_all(&dir).unwrap();
    let saved = dir.join("saved.txt");
    std::fs::write(dir.join("lib.tn"), "(def (dbl n:num) n * 2)\n").unwrap();
    let (lib, saved) = (format!("{module}.lib"), saved.to_str().unwrap());
    let inputs = [&format!(":load {lib}"), "(dbl 3)", ":t dbl", "nosuch", ":show", "(def (q n:num)", "  n |> dbl |> dbl)", "q", ":{", "1", "|> inc", ":}", &format!(":save {saved}")];
    let (out, err, _) = drive(inputs.iter().map(|l| line(l)).collect());
    assert_eq!(err, "<repl>:1:1: unknown name nosuch\n");
    let history = std::fs::read_to_string(saved).unwrap();
    let block = ":{\n(def @junction (apply step x) (step x))\n(def (inc n:num) n + 1)\n:}\n";
    assert_eq!(history, format!("{block}:load {lib}\n(dbl 3)\n(def (q n:num)\n  n |> dbl |> dbl)\nq\n:{{\n1\n|> inc\n:}}\n"));
    let mut s = Session::new(vec![crate::tenon_std::library(), super::table::library()]).unwrap();
    let mut replay = Given { inputs: history.lines().map(line).collect::<Vec<_>>().into_iter(), prompts: Vec::new(), names: Vec::new() };
    let (mut again, mut again_err) = (Vec::new(), Vec::new());
    session_loop(&mut s, &mut replay, &mut again, &mut again_err);
    assert_eq!(String::from_utf8(again_err).unwrap(), "");
    let values: String = out.lines().filter(|l| ["6", "24", "2"].contains(l)).map(|l| format!("{l}\n")).collect();
    assert_eq!(String::from_utf8(again).unwrap(), values);
    assert_eq!(s.history(), history);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn replay_reads_a_file_into_the_session_and_goes_on() {
    let dir = std::env::temp_dir().join(format!("tenon-replay-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (saved, again) = (dir.join("saved.txt"), dir.join("again.txt"));
    let (saved, again) = (saved.to_str().unwrap(), again.to_str().unwrap());
    let (out, err, _) = drive(["(def (dbl n:num) n * 2)", "k = (dbl 5)", ":{", "3", "|> dbl", ":}", &format!(":save {saved}")].iter().map(|l| line(l)).collect());
    assert_eq!((out.as_str(), err.as_str()), ("6\n", ""));
    std::fs::write(again, format!("(dbl 1)\n:replay {again}\nnosuch\n:q\n(dbl 2)\n")).unwrap();
    let inputs = ["(def (tri n:num) n * 3)", &format!(":replay {saved}"), "inc", "(tri k)", &format!(":replay {again}"), "inc"];
    let mut s = Session::new(vec![crate::tenon_std::library(), super::table::library()]).unwrap();
    let mut given = Given { inputs: inputs.iter().map(|l| line(l)).collect::<Vec<_>>().into_iter(), prompts: Vec::new(), names: Vec::new() };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    session_loop(&mut s, &mut given, &mut out, &mut err);
    let (out, err) = (String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap());
    let echoed = "> :{\n  .. (def @junction (apply step x) (step x))\n  .. (def (inc n:num) n + 1)\n  .. :}\n> (def (dbl n:num) n * 2)\n> k = (dbl 5)\n> :{\n  .. 3\n  .. |> dbl\n  .. :}\n6\n";
    let want = format!("{echoed}7\n30\n> (dbl 1)\n2\n> :replay {again}\n> nosuch\n> :q\n3\n");
    assert_eq!(err, format!("{again} is being replayed already\n<repl>:1:1: unknown name nosuch\n"));
    assert_eq!(out, want, "the lines replayed are written after their prompts; :q ends the replay only");
    assert!(given.names.last().unwrap().contains(&"dbl".to_string()), "Tab completes a name the replay defined");
    let history = s.history();
    assert!(history.starts_with("(def (tri n:num) n * 3)\n:{\n(def @junction") && history.ends_with("inc\n(tri k)\n(dbl 1)\ninc\n"), "{history}");
    assert!(!history.contains(":replay"), "{history}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[cfg(feature = "repl")]
mod editor {
    use crate::shell::Input;
    use crate::shell::editor::{Names, input_of};
    use rustyline::completion::Completer;
    use rustyline::error::ReadlineError;

    fn complete(names: &Names, line: &str) -> (usize, Vec<String>) {
        let history = rustyline::history::DefaultHistory::new();
        names.complete(line, line.len(), &rustyline::Context::new(&history)).unwrap()
    }

    #[test]
    fn tab_completes_the_word_before_the_cursor() {
        let names = Names::new(["inc", "index", "toy.max_depth", "union"].map(String::from).to_vec());
        assert_eq!(complete(&names, "(union (in"), (8, vec!["inc".to_string(), "index".to_string()]));
        assert_eq!(complete(&names, "x |> toy.m"), (5, vec!["toy.max_depth".to_string()]));
        assert_eq!(complete(&names, ":sh"), (0, vec![":show".to_string()]));
        assert_eq!(complete(&names, ":re").1, [":reload", ":replay"]);
        assert_eq!(complete(&names, "(zz").1, Vec::<String>::new());
    }

    #[test]
    fn ctrl_c_cancels_and_other_errors_end() {
        assert!(matches!(input_of(Ok("1".into())), Input::Line(l) if l == "1"));
        assert!(matches!(input_of(Err(ReadlineError::Interrupted)), Input::Cancel));
        assert!(matches!(input_of(Err(ReadlineError::Eof)), Input::End));
    }
}
