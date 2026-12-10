import CoreAudio
import AudioToolbox
import Foundation

/// Micro của máy (Core Audio): liệt kê, nhận biết loại (có sẵn / gắn ngoài / Bluetooth…) và chọn micro cho AVAudioEngine.
struct AudioInput: Identifiable, Hashable {
    enum Kind { case builtIn, jack, usb, bluetooth, iPhone, virtual, other }
    let id: AudioDeviceID
    let uid: String
    let name: String
    let kind: Kind

    func kindLabel(_ vi: Bool) -> String {
        switch kind {
        case .builtIn: return vi ? "Có sẵn" : "Built-in"
        case .jack: return vi ? "Gắn ngoài (jack 3,5 mm)" : "External (3.5 mm jack)"
        case .usb: return vi ? "Gắn ngoài (USB)" : "External (USB)"
        case .bluetooth: return "Bluetooth"
        case .iPhone: return "iPhone"
        case .virtual: return vi ? "Ảo" : "Virtual"
        case .other: return vi ? "Gắn ngoài" : "External"
        }
    }

    var symbol: String {
        switch kind {
        case .builtIn: return "laptopcomputer"
        case .jack: return "headphones"
        case .usb, .other: return "mic"
        case .bluetooth: return "airpods"
        case .iPhone: return "iphone"
        case .virtual: return "waveform"
        }
    }
}

enum AudioDevices {
    private static func address(_ selector: AudioObjectPropertySelector,
                                _ scope: AudioObjectPropertyScope = kAudioObjectPropertyScopeGlobal) -> AudioObjectPropertyAddress {
        AudioObjectPropertyAddress(mSelector: selector, mScope: scope, mElement: kAudioObjectPropertyElementMain)
    }

    private static func string(_ id: AudioObjectID, _ selector: AudioObjectPropertySelector) -> String? {
        var addr = address(selector)
        var value: Unmanaged<CFString>?
        var size = UInt32(MemoryLayout<Unmanaged<CFString>?>.size)
        guard AudioObjectGetPropertyData(id, &addr, 0, nil, &size, &value) == noErr, let v = value else { return nil }
        return v.takeRetainedValue() as String
    }

    private static func hasInput(_ id: AudioDeviceID) -> Bool {
        var addr = address(kAudioDevicePropertyStreamConfiguration, kAudioDevicePropertyScopeInput)
        var size: UInt32 = 0
        guard AudioObjectGetPropertyDataSize(id, &addr, 0, nil, &size) == noErr, size > 0 else { return false }
        let raw = UnsafeMutableRawPointer.allocate(byteCount: Int(size), alignment: MemoryLayout<AudioBufferList>.alignment)
        defer { raw.deallocate() }
        guard AudioObjectGetPropertyData(id, &addr, 0, nil, &size, raw) == noErr else { return false }
        let list = UnsafeMutableAudioBufferListPointer(raw.assumingMemoryBound(to: AudioBufferList.self))
        return list.contains { $0.mNumberChannels > 0 }
    }

    private static func kind(_ id: AudioDeviceID) -> AudioInput.Kind {
        var addr = address(kAudioDevicePropertyTransportType)
        var t: UInt32 = 0
        var size = UInt32(MemoryLayout<UInt32>.size)
        guard AudioObjectGetPropertyData(id, &addr, 0, nil, &size, &t) == noErr else { return .other }
        switch t {
        case kAudioDeviceTransportTypeBuiltIn:
            // Tai nghe cắm jack 3,5 mm cũng báo là "built-in": phân biệt bằng nguồn dữ liệu ('emic') hoặc tên.
            return isExternalJack(id) ? .jack : .builtIn
        case kAudioDeviceTransportTypeUSB: return .usb
        case kAudioDeviceTransportTypeBluetooth, kAudioDeviceTransportTypeBluetoothLE: return .bluetooth
        case kAudioDeviceTransportTypeContinuityCaptureWired, kAudioDeviceTransportTypeContinuityCaptureWireless: return .iPhone
        case kAudioDeviceTransportTypeVirtual, kAudioDeviceTransportTypeAggregate, kAudioDeviceTransportTypeAutoAggregate: return .virtual
        default: return .other
        }
    }

    private static func isExternalJack(_ id: AudioDeviceID) -> Bool {
        var addr = address(kAudioDevicePropertyDataSource, kAudioDevicePropertyScopeInput)
        var src: UInt32 = 0
        var size = UInt32(MemoryLayout<UInt32>.size)
        if AudioObjectGetPropertyData(id, &addr, 0, nil, &size, &src) == noErr {
            if src == 0x656D_6963 { return true }    // 'emic'
            if src == 0x696D_6963 { return false }   // 'imic'
        }
        return (string(id, kAudioObjectPropertyName) ?? "").localizedCaseInsensitiveContains("external")
    }

    /// Mọi thiết bị có đầu vào (micro).
    static func inputs() -> [AudioInput] {
        var addr = address(kAudioHardwarePropertyDevices)
        var size: UInt32 = 0
        guard AudioObjectGetPropertyDataSize(AudioObjectID(kAudioObjectSystemObject), &addr, 0, nil, &size) == noErr else { return [] }
        var ids = [AudioDeviceID](repeating: 0, count: Int(size) / MemoryLayout<AudioDeviceID>.size)
        guard AudioObjectGetPropertyData(AudioObjectID(kAudioObjectSystemObject), &addr, 0, nil, &size, &ids) == noErr else { return [] }
        return ids.filter(hasInput).compactMap { id in
            guard let uid = string(id, kAudioDevicePropertyDeviceUID) else { return nil }
            return AudioInput(id: id, uid: uid, name: string(id, kAudioObjectPropertyName) ?? uid, kind: kind(id))
        }
    }

    /// Micro mặc định của macOS (System Settings → Sound → Input).
    static func defaultInput() -> AudioInput? {
        var addr = address(kAudioHardwarePropertyDefaultInputDevice)
        var id: AudioDeviceID = 0
        var size = UInt32(MemoryLayout<AudioDeviceID>.size)
        guard AudioObjectGetPropertyData(AudioObjectID(kAudioObjectSystemObject), &addr, 0, nil, &size, &id) == noErr else { return nil }
        return inputs().first { $0.id == id }
    }

    /// Micro sẽ dùng: micro đã chọn nếu đang cắm, không thì micro mặc định của macOS.
    static func resolve(uid: String?) -> AudioInput? {
        if let uid, !uid.isEmpty, let d = inputs().first(where: { $0.uid == uid }) { return d }
        return defaultInput()
    }

    /// Gắn micro cho một audio unit đầu vào (inputNode của AVAudioEngine).
    @discardableResult
    static func use(_ device: AudioDeviceID, on unit: AudioUnit) -> Bool {
        var dev = device
        return AudioUnitSetProperty(unit, kAudioOutputUnitProperty_CurrentDevice, kAudioUnitScope_Global, 0,
                                    &dev, UInt32(MemoryLayout<AudioDeviceID>.size)) == noErr
    }

    /// Gọi `changed` (trên main queue) khi cắm / rút micro hoặc đổi micro mặc định.
    static func observe(_ changed: @escaping () -> Void) {
        for sel in [kAudioHardwarePropertyDevices, kAudioHardwarePropertyDefaultInputDevice] {
            var addr = address(sel)
            AudioObjectAddPropertyListenerBlock(AudioObjectID(kAudioObjectSystemObject), &addr, .main) { _, _ in changed() }
        }
    }
}
