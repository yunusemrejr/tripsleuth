#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
bin="$(mktemp "${TMPDIR:-/tmp}/tripsleuth-kernel.XXXXXXXX")"
obj="${bin}.o"
freeze_obj="${bin}.freeze.o"
noise_obj="${bin}.noise.o"
trap 'rm -f "$bin" "$obj" "$freeze_obj" "$noise_obj"' EXIT
clang -std=c99 -Wall -Wextra -Werror -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer -g -c "$root/core/tripsleuth_core.c" -o "$obj"
clang -std=c99 -Wall -Wextra -Werror -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer -g -c "$root/core/freeze.c" -o "$freeze_obj"
clang -std=c99 -Wall -Wextra -Werror -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer -g -c "$root/core/noise.c" -o "$noise_obj"
clang++ -std=c++17 -Wall -Wextra -Werror -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer -g "$obj" "$freeze_obj" "$noise_obj" "$root/ml/tripsleuth_ml.cpp" "$root/tests/kernel_test.cpp" -o "$bin"
"$bin"
printf '%s\n' 'kernel sanitizer tests passed'
