import QuillKit
import SwiftUI

/// Settings: the Claude API key for word lookups (#1235), and the versions.
struct SettingsView: View {
    @Environment(\.dismiss) private var dismiss
    @State private var key = ""
    @State private var keySet = ClaudeKey.isSet
    @State private var error: String?
    @AppStorage(DeviceName.key) private var deviceName = DeviceName.fallback

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    SecureField(keySet ? "Saved. Paste a new key to replace it" : "sk-ant-…", text: $key)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                    Button("Save Key") { save() }
                        .disabled(key.trimmingCharacters(in: .whitespaces).isEmpty)
                    if let error {
                        Label(error, systemImage: "exclamationmark.triangle")
                            .foregroundStyle(.red)
                    }
                } header: {
                    Text("Claude API key")
                } footer: {
                    Text(
                        "Used only when you select a word and choose Look Up Word. It's kept in the iPhone's Keychain. Quill never sends your manuscript, only the selected word and the paragraph around it."
                    )
                }
                Section {
                    TextField("Device name", text: $deviceName)
                        .autocorrectionDisabled()
                } header: {
                    Text("This iPhone")
                } footer: {
                    Text(
                        "Names this phone in a book's history. A book set to keep a branch per device writes this phone's edits on a branch named for it, such as phone/matts-iphone, until you merge them."
                    )
                }
                Section("About") {
                    LabeledContent("Quill core", value: Core.version)
                }
            }
            .navigationTitle("Settings")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { dismiss() }
                }
            }
        }
    }

    private func save() {
        do {
            try ClaudeKey.save(key)
            key = ""
            keySet = true
            error = nil
        } catch {
            self.error = describe(error)
        }
    }
}

/// The name this phone goes by in a book's history and, in a book that keeps
/// a branch per device (#1364), in its branch name. iOS no longer reports the
/// name the owner gave the phone, so the author can set it in Settings.
enum DeviceName {
    static let key = "deviceName"
    static let fallback = "iPhone"

    /// The name set in Settings, or "iPhone".
    static var current: String {
        let name = UserDefaults.standard.string(forKey: key)?
            .trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        return name.isEmpty ? fallback : name
    }
}
