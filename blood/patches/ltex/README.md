# Bundled language detection

The two LTeX+ 19.0.0 classes in the [patch](detectors.patch) construct
LanguageTool's multilingual spelling rules even for a fixed locale.
Both already consult the identifier only in automatic mode. Kotlin
`lazy` defers each constructor, including the completion provider's.
The upstream standard-output workaround is serialized and restores
the stream even on failure. The grammar engine, rules, locale selection
and language lists are unchanged.

[The launcher](../../services/ltex.sh) verifies the small overlay before
prepending it to the bundled classpath. Its archive contains the changed
Kotlin sources, notices and MPL 2.0. The original server JAR is untouched.
Missing or mismatched overlays fall back to the upstream implementation.
Custom servers bypass this launcher. Drop the overlay and its packaging
entry when upstream provides equivalent behavior. Recheck both paths
before updating the server pin.

## Rebuild and verify

From `blood/`, check out [the pinned upstream source](https://github.com/ltex-plus/ltex-ls-plus/tree/2c822b788fc6273645a2f29a2dae4f6dff908ce8)
in a separate directory. Put the six compiler JARs listed in
[rebuild.py](rebuild.py) in another directory. They are published on
[Maven Central](https://repo.maven.apache.org/maven2/org/jetbrains/).
The Kotlin modules are under `kotlin/<artifact>/<version>/` and the
coroutines module is under `kotlinx/<artifact>/<version>/`. The script
checks their SHA-256 digests and takes the JRE, standard library,
annotations and LanguageTool dependencies from the prepared server.

```sh
python3 -B patches/ltex/rebuild.py /path/to/ltex-ls-plus /path/to/jars "$(sh services/ltex.sh prepare)"
python3 -B tests/ltex_detector.py
python3 -B tests/ltex_resources.py
python3 -B tests/ltex.py --binary out/ttt
```

The default compares the rebuilt archive byte for byte. For an intentional
update, use `--write`, review the source and digest, update `overlay_sha`
in the launcher and repeat the checks. No compiler is needed at runtime.
The direct server test uses JVM class initialization logs in a private
temporary directory and the app's expanded heap for the mixed-language
completion workload. The app journeys exercise the normal startup heap.
