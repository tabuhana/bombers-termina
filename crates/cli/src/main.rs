mod args;
mod candidates;
mod find;
mod notebook;
mod run;
mod show;
#[cfg(test)]
mod tests;

use clap_complete::CompleteEnv;

fn main() -> anyhow::Result<()> {
    // Answers a Tab press and exits, so it has to come before anything prints.
    CompleteEnv::with_factory(args::for_completion).complete();
    let args = match args::parse(std::env::args_os()) {
        Ok(args) => args,
        // Help, version and usage errors keep clap's own printing and exit code.
        Err(error) => match error.downcast::<clap::Error>() {
            Ok(error) => error.exit(),
            Err(error) => return Err(error),
        },
    };
    let command = args.into_command()?;
    let mut notebook = notebook::open()?;
    run::run(command, &mut notebook, &mut std::io::stdout().lock())
}
