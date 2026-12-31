import Foundation

/// Which relays answer. Each is asked with a token of nobody's, a few times, since a datagram may get lost.
public enum RelayCheck {
    public static func answering(_ relays: [Address], within time: Double = 2, _ then: @escaping ([Address]) -> Void) {
        let queue = DispatchQueue(label: "clawban.link.check")
        let token = PairingOffer.newSecret()
        var found: Set<Address> = []
        var port: Socket?
        func asks(_ relay: Address, cookie: Data = Data()) { port?.send(Data([0x52, 0x02]) + token + cookie, to: relay) }
        queue.async {
            port = Socket(0, queue: queue, heard: { all in
                for (data, from) in all where relays.contains(from) && data.first == 0x52 {
                    if data.count == 18, data[1] == 0xC7 { asks(from, cookie: Data(data[2...])) }
                    if data.count == 2, data[1] == 0xFF { found.insert(from) }
                }
            }, broke: {})
            for wait in stride(from: 0, to: time - 0.4, by: 0.4) {
                queue.asyncAfter(deadline: .now() + wait) { for relay in relays where !found.contains(relay) { asks(relay) } }
            }
            queue.asyncAfter(deadline: .now() + time) {
                port = nil
                then(relays.filter(found.contains))
            }
        }
    }
}
