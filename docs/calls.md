# One-to-one web calls

Open a direct conversation with a teammate. Both participants select Call and
Join call in the same DM. No outbound ring is sent. Each person grants microphone
permission. After connecting, select Share screen to open the browser picker.
Leave the conversation to disconnect. Signaling expires after 25 seconds without
a heartbeat or when the workspace object restarts.

Without configuration, only direct network paths are tried. For separate networks
set the optional CALL_ICE_SERVERS Worker secret to a JSON array of RTCIceServer
objects for a STUN or TURN provider you operate. The browser receives these
values. Only use credentials you can share with members, with limited lifetimes
and quotas. A peer-to-peer connection can reveal network addresses to the other
participant. No media is recorded by Yaklet.

Test both ends, disconnection, screen picker cancellation and restrictive NATs
in your deployment. Automated tests cover workspace signaling and access checks.
