# Code examples

[日本語](README.ja.md)

Each example includes source code, a command to run it, and the expected output. Follow [Getting started](../site/getting-started.md) to set up `reml`, then run the commands from the repository root.

Start with [template expansion](parsing/template_expansion/README.md). It combines small parsers to replace names in a string with their values.

For audio, follow the [reml-sound instructions](../../libraries/packages/reml-sound/README.md). [Star tones](../../libraries/packages/reml-sound/examples/star_tone.reml) and [Three against four](../../libraries/packages/reml-sound/examples/rhythm.reml) generate WAV files without speakers. [Collecting stars](../../libraries/packages/reml-sound/examples/stars.reml) controls sound effects and background music in a fixed-step update loop.

For compiler test inputs, see [test examples](../../tests/examples/README.md). For a guided introduction, read [Programming in Reml](../books/programming/README.md).

## Basics

- [Bit operations and exponentiation](basics/bit_operations/README.md) — manipulate permission flags and use the `**` operator
- [Import aliases and pipes](basics/path_member_import_pipe/README.md) — combine `use` aliases with `|>`

## GUI

Pass two functions to `Gui.run`. The `update` function handles input and updates state. The `view` function builds the interface from that state. All three examples share the same [GUI setup](#gui-setup).

- [Temperature converter](gui/temperature/README.md) — enter Celsius or Fahrenheit to update the other field
- [Calculator](gui/calculator/README.md) — arrange digit and operator buttons and display arithmetic results
- [To-do list](gui/todo/README.md) — add, complete, and remove tasks and track progress with a bar

## 2D games

Pass `Game.run` an `update` function to process input and advance the game and a `draw` function to render the board. Complete the [GUI setup](#gui-setup) first.

- [Snake](games/snake/README.md) — move at fixed intervals and grow after eating an apple
- [Reversi](games/reversi/README.md) — scan eight directions, flip pieces, and determine whose turn comes next
- [Minesweeper](games/minesweeper/README.md) — count neighboring mines and reveal connected empty cells

## Collections

- [Queue](collections/queue/README.md) — try first-in, first-out operations
- [Traverse a linked list with `for`](collections/linked_list/README.md) — implement `IntoIter` for a custom type
- [Binary search tree](collections/binary_search_tree/README.md) — rebuild values during insertion
- [In-place binary search tree](collections/binary_search_tree_in_place/README.md) — modify a tree through a `&write` borrow
- [Enumerate combinations](collections/combinations/README.md) — use bit strings to select subsets
- [Shortest paths with breadth-first search](collections/shortest_path/README.md) — use adjacency lists and a `Queue`

## Sorting

- [Insertion sort on fixed-size arrays and buffers](sorting/arrays_and_buffers/README.md) — apply one algorithm to two sequence types
- [Sort fixed-size arrays of any length](sorting/fixed_slices/README.md) — write a length-independent function with `&write int[]`
- [Shuffle data](sorting/shuffle/README.md) — compare the standard `shuffle` with a handwritten Fisher–Yates shuffle

## Numerical methods

- [Fibonacci numbers by matrix exponentiation](numerics/fibonacci_matrix/README.md) — use fixed-size 2D arrays and repeated squaring
- [Miller–Rabin primality test](numerics/miller_rabin/README.md) — test the entire `u64` range
- [Integral images](numerics/integral_image/README.md) — sum rectangular regions in constant time
- [Fit a line with gradient descent](numerics/gradient_descent_line_fit/README.md) — find the slope and intercept that minimize mean squared error
- [Search bit strings with a genetic algorithm](numerics/genetic_algorithm/README.md) — use selection, crossover, and mutation
- [Simulate weather with a Markov chain](numerics/markov_chain/README.md) — generate tomorrow's weather from today's state and transition probabilities
- [Infer weather with a hidden Markov model](numerics/hidden_markov_model/README.md) — reconstruct weather from umbrella sightings with the Viterbi algorithm
- [Complex arithmetic](numerics/complex_numbers/README.md) — perform basic operations, take conjugates, and handle division by zero
- [Newton's method over complex numbers](numerics/complex_newton/README.md) — find all three roots of z³ − 1 = 0
- [Discrete Fourier transform](numerics/discrete_fourier_transform/README.md) — implement the DFT directly from its definition
- [Count zeros with the argument principle](numerics/argument_principle/README.md) — count polynomial zeros inside a circle
- [Shade a sphere with text](numerics/sphere_shading/README.md) — compute brightness from the dot product of the normal and light direction
- [Affine transformations on the GPU](numerics/gpu_affine/README.md) — send data to Metal and compare the results with a CPU reference

## Parallel processing

- [Count primes](parallel/prime_count/README.md) — split trial division into ranges and count with `Par.generate`
- [Draw the Mandelbrot set](parallel/mandelbrot/README.md) — generate rows in parallel and print them in order
- [Build a histogram](parallel/histogram/README.md) — combine frequency tables with `Par.reduce_chunks`
- [Segmented sieve of Eratosthenes](parallel/segmented_sieve/README.md) — use `Par.reduce_range` and an immutable list of primes

## File I/O

- [Write text and read it line by line](file_io/text_file/README.md) — write, append, and iterate over lines
- [Concatenate two files](file_io/join_files/README.md) — manage multiple resources with `with` and copy streams
- [Save concatenated output only on success](file_io/join_files_atomically/README.md) — preserve existing output on failure

## Networking

- [Build a web server](networking/web_server/README.md) — use a route table and JSON responses

## C interoperability

- [C-compatible linked list](interop/c_linked_list/README.md) — update nodes allocated by C from Reml
- [Threads that return results, and a lock](interop/worker_threads/README.md) — run closures on OS threads and build a lock from atomic operations
- [A closure called by the audio output](interop/audio_callback/README.md) — generate a waveform in a CoreAudio callback

## Parsing

- [Read a configuration file](parsing/settings_file/README.md) — parse comments and three kinds of values
- [Expand a template](parsing/template_expansion/README.md) — replace `{{name}}` with a value
- [Report parse errors](parsing/error_messages/README.md) — show the line that failed and explain why
- [Read nested arrays](parsing/nested_arrays/README.md) — recursively parse a subset of JSON
- [Arithmetic calculator](parsing/calculator/README.md) — evaluate expressions from standard input with parser combinators

## GUI setup

Run the GUI and 2D game examples on a desktop. Headless checks use the same libraries.

1. On macOS arm64, follow the [development environment guide](../guides/runtime/gui.md#開発機で実行する) to set up Reskia and AccessKit.
2. Follow the [GUI instructions](../../tests/examples/gui/README.md#実行) and set `REML_RUST_RUNTIME_PATH` to the static library with GUI support.
3. In the same terminal, switch to the repository root and prepare the build tool.

```bash
cargo build --offline --locked --manifest-path tools/reml/Cargo.toml \
  --features orc-jit --example gui_build
```

Run the command in each example's instructions. For instance, start the [temperature converter](gui/temperature/README.md) as follows.

```bash
python3 docs/examples/gui/run.py temperature
```

The [launcher](gui/run.py) resolves packages, builds with LLVM AOT in a temporary directory, and starts the program with the `gui` capability. Close the window to quit. If you built `gui_build` elsewhere, set `REML_GUI_BUILD` to its absolute path.

### Check without opening a window

With `--stdout`, the launcher adds `check.reml` to a temporary copy of `main.reml`. For GUI examples it calls `update` and `view`. For games it feeds a fixed sequence of inputs to `update`. Each example's output section includes the results and test code.

On macOS arm64, set `REML_GUI_RESKIA_BUILD_DIR` to use the same checks in the full example suite.

### Build timeouts

If a GUI or game build reports `backend stage timed out`, select an optimized backend as shown below and retry in the same terminal.

```bash
cargo build --offline --locked --release \
  --manifest-path compiler/backend/llvm/Cargo.toml --bin reml_backend
export REML_BACKEND="$PWD/compiler/backend/llvm/target/release/reml_backend"
```

## Check the results

```sh
node dev/scripts/examples_audit/site_examples.mjs --check
```

The checker compares standard output with `expected.stdout`. It runs examples that create files in a temporary directory and compares the results with `expected-files/`. Review the list of skipped examples for platform requirements such as GUI, games, and C interoperability.
