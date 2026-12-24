# Android engine bindings · VERA 0.4.9 reference

RA2 AI Online 1.0 packages its player application for Windows x64. This directory
retains two Rust libraries from the upstream Android port for developers
studying or adapting the engine. The Windows player package does not contain
an APK or an Android version of the local model lobby.

The JNI names below identify the upstream interface.

| Crate | Library | What it is |
|---|---|---|
| `lib_main/` (`vera20k-android`) | `libvera20k_android.so` | `android_main`, the JNI methods of `org.vera20k.VeraActivity` and `VeraHeadless`, and the hooks the engine reaches through statics |
| `lib_mappic/` (`vera20k-mappic`) | `libvera20k_mappic.so` | The map-picture helper, `org.vera20k.MapPictureService.nativeRun` |

The Gradle application, Kotlin runtime, app resources and signing setup live
in the separate [upstream Android shell](https://github.com/YuriPlanet/vera20k-shell).
The JNI class, method and symbol names must match the embedding application.
Verify compatibility before combining the libraries with other releases.

The [Android engineering notes](../docs/en/android.md) document the original
bridge. The fork removes Internet gameplay and the built-in updater.
For the Windows build see the [project guide](../README.md).
