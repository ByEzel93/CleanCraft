//! Which of the programs that wait at a port somebody started for their own work: development servers and databases.
//! What macOS and apps keep running is none of anybody's business here.

/// Programs that are servers themselves, and what people call them.
const SERVERS: &[(&str, &str)] = &[
    ("beam.smp", "Erlang"),
    ("caddy", "Caddy"),
    ("httpd", "Apache"),
    ("mariadbd", "MariaDB"),
    ("memcached", "Memcached"),
    ("mongod", "MongoDB"),
    ("mysqld", "MySQL"),
    ("nginx", "nginx"),
    ("postgres", "PostgreSQL"),
    ("redis-server", "Redis"),
    ("valkey-server", "Valkey"),
];

/// Programs that run what they are given. Some carry a version in their name, like `python3.15`.
const RUNNERS: &[&str] = &["bun", "deno", "dotnet", "java", "node", "php", "python", "ruby"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Goes by its own name wherever it runs.
    Server(&'static str),
    /// Works on a project; this is the tool or the script that runs.
    Project(String),
}

fn file_name(path: &str) -> &str {
    path.trim_end_matches('/').rsplit('/').next().unwrap_or(path)
}

/// `vite` for `…/node_modules/vite/bin/vite.js` and for `…/node_modules/.bin/vite`, `server` for `src/server.ts`.
fn script(path: &str) -> String {
    let package = path.rsplit_once("node_modules/").map(|(_, rest)| rest).filter(|rest| !rest.starts_with('.'));
    if let Some(rest) = package {
        let mut parts = rest.split('/');
        let first = parts.next().unwrap_or_default();
        return match parts.next() {
            Some(second) if first.starts_with('@') => format!("{first}/{second}"),
            _ => first.to_owned(),
        };
    }
    let name = file_name(path);
    let endings = [".js", ".mjs", ".cjs", ".ts", ".mts", ".py", ".rb", ".php", ".jar", ".dll"];
    endings.iter().find_map(|e| name.strip_suffix(e)).unwrap_or(name).to_owned()
}

/// What a runner runs, from the words it was started with. The first one is itself.
fn told(words: &[&str]) -> Option<String> {
    let mut rest = words.iter().skip(1);
    while let Some(word) = rest.next() {
        match *word {
            // `python -m http.server`, `java -jar app.jar`
            "-m" | "-jar" => return rest.next().map(|w| script(w)),
            // Code instead of a file, or a server without one.
            "-e" | "-c" | "-S" | "--eval" => return None,
            // These come with a word of their own.
            "-r" | "--require" | "--import" | "--loader" | "-cp" | "-classpath" => drop(rest.next()),
            "run" | "exec" | "x" => {}
            word if word.starts_with('-') => {}
            word => return Some(script(word)),
        }
    }
    None
}

/// `program` is the file that runs, `words` what it was started with, and `home` the person's home folder.
pub fn kind(program: &str, words: &[&str], home: &str) -> Option<Kind> {
    let name = file_name(program).to_lowercase();
    // Homebrew's Python is an app inside a framework. Any other app looks after what it starts itself.
    let in_app = program.contains(".app/") && !program.contains("/Python.app/");
    if in_app || program.starts_with("/System/") || program.starts_with("/usr/libexec/") {
        return None;
    }
    if let Some((_, title)) = SERVERS.iter().find(|(server, _)| *server == name) {
        return Some(Kind::Server(title));
    }
    let plain = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.' || c == '-');
    if RUNNERS.contains(&plain) {
        return Some(Kind::Project(told(words).unwrap_or_else(|| plain.to_owned())));
    }
    // `go run` builds into a temporary folder. Hidden folders and the library belong to tools.
    let built = program.contains("/go-build") || program.strip_prefix(home).is_some_and(|p| !p.starts_with("/Library/") && !p.contains("/."));
    built.then(|| Kind::Project(file_name(program).to_owned()))
}

/// Seconds from what `ps` says about how long something runs: `[[days-]hours:]minutes:seconds`.
pub fn seconds(text: &str) -> Option<u64> {
    let (days, rest) = text.split_once('-').map_or((Some(0), text), |(d, rest)| (d.parse().ok(), rest));
    let clock = rest.split(':').try_fold(0u64, |sum, part| Some(sum * 60 + part.parse::<u64>().ok()?))?;
    Some(days? * 86_400 + clock)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn servers_are_told_from_what_apps_run() {
        let home = "/Users/me";
        let kind = |line: &str| {
            let words: Vec<&str> = line.split(' ').collect();
            kind(words[0], &words, home)
        };
        let project = |name: &str| Some(Kind::Project(name.into()));
        for (line, want) in [
            ("/opt/homebrew/bin/node /Users/me/shop/node_modules/.bin/vite --port 3000", project("vite")),
            ("/opt/homebrew/bin/node --require ./a.js /Users/me/shop/node_modules/next/dist/bin/next dev", project("next")),
            ("/opt/homebrew/bin/node /Users/me/shop/node_modules/@nuxt/cli/bin/nuxi.mjs dev", project("@nuxt/cli")),
            ("/opt/homebrew/bin/node src/server.js", project("server")),
            ("/Users/me/.bun/bin/bun run dev", project("dev")),
            ("/opt/homebrew/F/Python.framework/Versions/3.15/Resources/Python.app/Contents/MacOS/Python -m http.server 8932", project("http.server")),
            ("/usr/local/bin/python3.12 manage.py runserver", project("manage")),
            ("/opt/homebrew/bin/php -S localhost:8000", project("php")),
            ("/opt/homebrew/Cellar/postgresql@18/18.6/bin/postgres -D data", Some(Kind::Server("PostgreSQL"))),
            ("/Users/me/api/target/debug/api", project("api")),
            ("/private/var/folders/x/T/go-build123/b001/exe/main", project("main")),
            ("/Applications/Editor.app/Contents/Resources/node server.js", None),
            ("/Users/me/.npm/_npx/ae52/node_modules/tool/bin/tool", None),
            ("/Users/me/Library/Application/helper", None),
            ("/usr/libexec/rapportd", None),
            ("/usr/sbin/cupsd", None),
        ] {
            assert_eq!(kind(line), want, "{line}");
        }
    }

    #[test]
    fn the_age_of_a_process_is_read() {
        assert_eq!(["04-03:11:28", "15:53:05", "02:07", "x"].map(seconds), [Some(4 * 86_400 + 11_488), Some(57_185), Some(127), None]);
    }
}
