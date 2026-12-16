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

## Test a pair locally

With the local development API running, run `npm run test:media` from
`web`. Open http://localhost:3001 in two independent browser profiles,
or point a debug Mac app at that origin with `YAKLET_WEB_URL`. Sign in as
Ana and Bob. Open the same DM and choose Call. Check for **Join test call**
on both clients before joining. Normal dev and production builds use real
devices. The test client replaces only Call and Clip inputs. Voice notes
still use a microphone.

Check that both ends connect, mute and unmute, then share in each direction.
Each player should show an advancing frame number. Leave and repeat with
the other person joining first. Record a few seconds with **Test camera**,
stop, attach and send. Play the recording on the other client. A relay
may be needed even on one Mac when pairing WebKit with another browser.
If both peers have exchanged descriptions but cannot connect, the attempt
ends after 30 seconds.

These synthetic tracks exercise playback, signaling and recording. Separately
test real device permissions, screen picker cancellation and restrictive
networks in your deployment.
