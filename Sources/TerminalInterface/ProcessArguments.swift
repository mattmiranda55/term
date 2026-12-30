import Darwin

/// The command line a process was started with, or nil if it has ended or belongs to another user.
public func processArguments(_ pid: pid_t) -> [String]? {
    var name = [CTL_KERN, KERN_PROCARGS2, pid]
    var size = 0
    guard sysctl(&name, 3, nil, &size, nil, 0) == 0 else { return nil }
    var bytes = [UInt8](repeating: 0, count: size)
    guard sysctl(&name, 3, &bytes, &size, nil, 0) == 0, size > MemoryLayout<Int32>.size else { return nil }

    // The layout is the argument count, the program's path, padding zeros, then each argument ending in a zero.
    let count = Int(bytes.withUnsafeBytes { $0.loadUnaligned(as: Int32.self) })
    let afterPath = bytes[MemoryLayout<Int32>.size..<size].drop { $0 != 0 }.drop { $0 == 0 }
    let arguments = afterPath.split(separator: 0, maxSplits: count, omittingEmptySubsequences: false).prefix(count)
    return arguments.map { String(decoding: $0, as: UTF8.self) }
}
