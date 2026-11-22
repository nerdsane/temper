#!/usr/bin/env bash
# Hold, beside each app the suite installs, the record admission journals on it now, and what it compiles of the app's
# module, so a change that moves what production reads of a record (a new IR encoding, a new library, a changed app)
# refreshes the held files from admission itself and never by hand.
#
# It runs checks/85-suite-verdicts-are-admissions, which leaves what admission journals now under its own target
# directory, copies each record and artefact found there over the one held in scenarios/suite/apps, and runs the check
# again, which must then pass. Run it from the repository's root on a machine with the pinned tools, as the check needs.
# Exit 0 means every held file is what admission journals now; anything else is the second run's exit.
set -uo pipefail
dir=scenarios/suite/apps
target="${TEMPER_V2_CHECK_LIBS:-${CARGO_TARGET_DIR:-$PWD/target}/checks/85-suite-verdicts-are-admissions}"
now="$target/suite-verdicts/now"
# A record left from an earlier run, for an app admission now refuses, is never copied.
rm -rf "$now"
checks/85-suite-verdicts-are-admissions >/dev/null
case $? in
    0 | 1) ;;
    *) echo "refresh-suite-verdicts: checks/85-suite-verdicts-are-admissions could not run"; exit 2 ;;
esac
for made in "$now"/*.verdict "$now"/*.artefact; do
    [ -e "$made" ] || continue
    if ! cmp -s "$made" "$dir/${made##*/}"; then
        cp "$made" "$dir/${made##*/}" || exit 2
        echo "refresh-suite-verdicts: $dir/${made##*/} is now what admission journals"
    fi
done
checks/85-suite-verdicts-are-admissions
