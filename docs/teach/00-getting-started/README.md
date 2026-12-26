# Lesson 00: Getting Started

## Overview

Before the other lessons, you need two tools on your computer:

- **`cargo`**, Rust's build tool and package manager. We use it to install
  `constructo`, and in later lessons to build programs that read Constructo
  files.
- **`constructo`**, the command line tool for checking Constructo files and
  working with them.

`constructo` is written in Rust and is published on
[crates.io](https://crates.io/crates/constructo), Rust's package registry, so
once you have `cargo`, a single command installs it.

## Step 1 - install Rust and cargo

You may already have `cargo`, perhaps from an earlier visit to this lesson. To
find out, run:

```console
$ cargo --version
cargo 1.98.1 (797e8a9bc 2026-08-05)
```

If it prints a version number like this, `cargo` is already installed and you
can skip ahead to [step 2](#step-2---install-constructo). Your version number
will probably be different, and that is fine. If you see an error such as
`command not found` instead, read on to install it.

The usual way to install Rust is with [rustup](https://rustup.rs), which
installs the Rust compiler and `cargo` together and keeps them up to date.

**On Linux or macOS**, run this in a terminal and accept the default options
when it asks:

```console
$ curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

When it finishes, close the terminal and open a new one, so that it picks up
the new tools.

**On Windows**, download and run `rustup-init.exe` from
[rustup.rs](https://rustup.rs). It may tell you that it needs the Microsoft
C++ build tools first; follow its instructions to install them, then run it
again. When it finishes, open a new terminal window.

Whichever you used, run `cargo --version` again to check that `cargo` is now
ready. If it still reports an error, see
[If something goes wrong](#if-something-goes-wrong) below.

## Step 2 - install constructo

Again, check first whether you already have it:

```console
$ constructo --version
constructo 0.3.0
```

If it prints version 0.3.0 or later, `constructo` is already installed and you
are ready for [lesson 01](../01-preferences-file/README.md). The lessons use
features that arrived in 0.3.0, so an older version needs upgrading first, as
described in [Keeping constructo up to date](#keeping-constructo-up-to-date).
If you see an error such as `command not found` instead, read on to install it.

Use `cargo` to download, build and install `constructo`:

```console
$ cargo install constructo
```

This builds `constructo` from its source code, so it takes a minute or two and
prints a lot of `Compiling ...` lines. When it has finished, check that it
works:

```console
$ constructo --version
constructo 0.3.0
```

That's it: you are ready for [lesson 01](../01-preferences-file/README.md).

## Keeping constructo up to date

To upgrade to the newest version, run the same command again:

```console
$ cargo install constructo
```

If you already have the newest version, `cargo` says so and does nothing. And
if you ever want to remove it:

```console
$ cargo uninstall constructo
```

## If something goes wrong

- **`cargo: command not found`, or Windows says `cargo` is not recognised.**
  The terminal you are using was probably opened before Rust was installed.
  Open a new terminal and try again. If that does not help, `cargo` is not on
  your `PATH`: rustup installs it in the `.cargo/bin` folder of your home
  folder, and that folder needs to be on your `PATH`.
- **`constructo: command not found` after `cargo install` succeeded.** This is
  the same problem: `cargo install` also puts programs in `.cargo/bin`, so that
  folder needs to be on your `PATH`.
- **`cargo install` fails with an error about a linker.** On Linux, the Rust
  compiler needs a C toolchain to link programs. Install your system's build
  tools, for example `sudo apt install build-essential` on Debian or Ubuntu,
  and try again. On Windows, this means the Microsoft C++ build tools are
  missing, as described in step 1.
