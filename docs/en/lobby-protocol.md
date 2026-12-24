# Upstream protocol archive · VERA 0.4.9

The VERA 0.4.9 documentation described a public account service, Internet
rooms, remote matchmaking, watching and relay admission. RA2 AI Online 1.0
removes these services. Local model seats use a one-time invitation and
loopback transport. Desktop LAN rooms discover one another directly.
Neither requires an upstream account or a relay.

The retained `services/relay-protocol` crate defines shared data formats.
A format definition does not start a server. See [local and LAN
networking](Networking.md) for the supported match flows.

## Protocol sections in the original specification

[VERA 0.4.9 · Protocol v4](https://github.com/YuriPlanet/vera20k/blob/e7aa8bf0230425835d74643e2c38b6cd5cd0acb2/docs/en/lobby-protocol.md)

- <a id="sign-in-headers"></a>[Sign-in headers](https://github.com/YuriPlanet/vera20k/blob/e7aa8bf0230425835d74643e2c38b6cd5cd0acb2/docs/en/lobby-protocol.md#sign-in-headers)
- <a id="official-online-rulesets"></a>[Official online rulesets](https://github.com/YuriPlanet/vera20k/blob/e7aa8bf0230425835d74643e2c38b6cd5cd0acb2/docs/en/lobby-protocol.md#official-online-rulesets)
- <a id="room-list-summaries"></a>[Room list summaries](https://github.com/YuriPlanet/vera20k/blob/e7aa8bf0230425835d74643e2c38b6cd5cd0acb2/docs/en/lobby-protocol.md#room-list-summaries)
- <a id="visiting-the-lobby"></a>[Visiting the lobby](https://github.com/YuriPlanet/vera20k/blob/e7aa8bf0230425835d74643e2c38b6cd5cd0acb2/docs/en/lobby-protocol.md#visiting-the-lobby)
- <a id="watching"></a>[Watching](https://github.com/YuriPlanet/vera20k/blob/e7aa8bf0230425835d74643e2c38b6cd5cd0acb2/docs/en/lobby-protocol.md#watching)
- <a id="relay-probes"></a>[Relay probes](https://github.com/YuriPlanet/vera20k/blob/e7aa8bf0230425835d74643e2c38b6cd5cd0acb2/docs/en/lobby-protocol.md#relay-probes)
- <a id="quick-match"></a>[Quick Match](https://github.com/YuriPlanet/vera20k/blob/e7aa8bf0230425835d74643e2c38b6cd5cd0acb2/docs/en/lobby-protocol.md#quick-match)
- <a id="accounts"></a>[Accounts](https://github.com/YuriPlanet/vera20k/blob/e7aa8bf0230425835d74643e2c38b6cd5cd0acb2/docs/en/lobby-protocol.md#accounts)
- <a id="survival-leaderboard"></a>[Survival leaderboard](https://github.com/YuriPlanet/vera20k/blob/e7aa8bf0230425835d74643e2c38b6cd5cd0acb2/docs/en/lobby-protocol.md#survival-leaderboard)
- <a id="ranked-games"></a>[Ranked games](https://github.com/YuriPlanet/vera20k/blob/e7aa8bf0230425835d74643e2c38b6cd5cd0acb2/docs/en/lobby-protocol.md#ranked-games)
- <a id="map-library"></a>[Map library](https://github.com/YuriPlanet/vera20k/blob/e7aa8bf0230425835d74643e2c38b6cd5cd0acb2/docs/en/lobby-protocol.md#map-library)
