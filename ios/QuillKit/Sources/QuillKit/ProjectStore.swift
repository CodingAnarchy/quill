import Foundation
import Observation

/// The open project, as the views see it: its details and chapter list,
/// refreshed from the core after anything that can change them.
@MainActor
@Observable
public final class ProjectStore {
    public private(set) var info: ProjectInfo?
    public private(set) var chapters: [ChapterInfo] = []
    /// The last failure to open or read, for the view to show.
    public private(set) var error: String?
    public private(set) var url: URL?
    /// The `origin` the project pulls from, if it has one.
    public private(set) var remote: String?
    /// True while a pull or sync is running.
    public private(set) var pulling = false
    /// In a book that keeps a branch per device (#1364), how many of main's
    /// commits this phone's branch didn't have at the last sync.
    public private(set) var mainWaiting: UInt32 = 0

    private var project: QuillProject?

    public init() {}

    /// Open the project in `folder`, replacing any open one.
    public func open(_ folder: URL) {
        project = nil  // release the old project's lock first
        do {
            let opened = try QuillProject.open(path: folder.path)
            project = opened
            url = folder
            error = nil
            refresh()
        } catch {
            self.error = describe(error)
            info = nil
            chapters = []
            url = nil
        }
    }

    /// Re-read the project's details and chapter list from the core.
    public func refresh() {
        guard let project else { return }
        do {
            info = try project.info()
            chapters = try project.chapters()
            remote = try project.remoteUrl()
        } catch {
            self.error = describe(error)
        }
    }

    /// Close the project.
    public func close() {
        project = nil
        info = nil
        chapters = []
        url = nil
        remote = nil
        error = nil
    }

    /// Switch a series to book `index`.
    public func selectBook(_ index: UInt32) {
        do {
            try project?.setActiveBook(index: index)
        } catch {
            self.error = describe(error)
        }
        refresh()
    }

    /// Pull the remote's changes and refresh the chapter list. Returns the
    /// core's message for the author ("Pulled the latest changes…"). The
    /// caller supplies the token first (``Library/useToken(for:)``).
    public func pull() async throws -> String {
        guard let project else { return "" }
        pulling = true
        defer { pulling = false }
        let message = try await Task.detached { try project.pull() }.value
        refresh()
        return message
    }

    /// Sync with the remote (#1233): commit this phone's saved edits with
    /// `commitMessage`, merge the remote's, and push, or park conflicting work
    /// on a `phone/<date>` draft. A book that keeps a branch per device
    /// (#1364) syncs `device`'s own branch instead. Returns `nil` when a sync
    /// is already running. The caller saves the open chapter and supplies the
    /// token first.
    public func sync(commitMessage: String, device: String = "iPhone") async throws -> SyncReport? {
        guard let project, !pulling else { return nil }
        pulling = true
        defer { pulling = false }
        let report = try await Task.detached {
            try project.sync(commitMessage: commitMessage, device: device)
        }.value
        mainWaiting = report.mainWaiting
        refresh()
        return report
    }

    /// Whether the open book keeps a branch per device (#1364).
    public var deviceBranches: Bool {
        (try? project?.deviceBranches()) ?? false
    }

    /// Bring main's edits into this phone's branch (#1364). Returns `nil`
    /// when a sync is already running. The caller saves the open chapter and
    /// supplies the token first.
    public func mergeMain() async throws -> MainMergeReport? {
        guard let project, !pulling else { return nil }
        pulling = true
        defer { pulling = false }
        let report = try await Task.detached { try project.mergeMain() }.value
        if report.clashes.isEmpty { mainWaiting = 0 }
        refresh()
        return report
    }

    /// Give the open book version history if it has none, as the desktop does
    /// (#1296). Returns whether a history was started just now. A book the
    /// author manages with Git, or one inside a larger repository, is left
    /// alone.
    @discardableResult
    public func startHistory() async -> Bool {
        guard let project else { return false }
        return (try? await Task.detached { try project.startHistory() }.value) ?? false
    }

    /// Snapshot the book's saved chapters into its history (#1297), if it's a
    /// history Quill started. A book in iCloud names `device` in the snapshot,
    /// so the history says which device each version came from (#1298).
    /// Returns whether a snapshot was taken. The caller saves the open chapter
    /// first.
    @discardableResult
    public func snapshot(device: String = "iPhone") async throws -> Bool {
        guard let project else { return false }
        let synced = isSynced
        return try await Task.detached {
            synced ? try project.snapshotFrom(device: device) : try project.snapshot()
        }.value
    }

    /// Whether the open book is in iCloud Drive (#1298), where each device
    /// keeps its own history and editor state.
    public var isSynced: Bool {
        (try? project?.isSynced()) ?? false
    }

    /// The conflict copies beside the book's chapters (#1298): the other
    /// device's version of each chapter changed on both before they synced.
    public func conflictCopies() -> [ConflictCopy] {
        (try? project?.conflictCopies()) ?? []
    }

    /// Open `chapter` for editing. Each save refreshes the chapter list, so
    /// its word counts stay current.
    public func editor(for chapter: ChapterInfo) throws -> ChapterEditor {
        guard let project else {
            throw QuillError.Io(message: "No project is open.")
        }
        return try ChapterEditor(project: project, chapter: chapter) { [weak self] in
            self?.refresh()
        }
    }

    /// The project's TODO marker (`xxx` unless `book.toml` sets another).
    public var todoMarker: String {
        (try? project?.todoMarker()) ?? "xxx"
    }

    /// Every TODO marker in the active book (#1237). Reads only chapters
    /// whose cached marker count is nonzero.
    public func markers() -> [MarkerInfo] {
        (try? project?.markers()) ?? []
    }

    /// The story bible's pages (#1236), read-only.
    public func biblePages() -> [BiblePage] {
        (try? project?.biblePages()) ?? []
    }

    /// A bible page's text, without front matter.
    public func biblePage(_ page: BiblePage) throws -> String {
        guard let project else { return "" }
        return try project.biblePage(path: page.path)
    }

    /// The open findings the desktop's analysis saved, in manuscript order.
    public func findings() -> [FindingInfo] {
        (try? project?.findings()) ?? []
    }

    /// Where in its chapter a finding points (UTF-16), if it quotes a phrase
    /// the chapter contains.
    public func passage(for finding: FindingInfo) -> NSRange? {
        guard let project, let index = finding.chapterIndex,
            let span = try? project.findingPassage(index: index, summary: finding.summary)
        else { return nil }
        return NSRange(location: Int(span.start), length: Int(span.length))
    }

    /// True while an export is running.
    public private(set) var exporting = false

    /// Export the open book as `kind` into `folder` (#1300), off the main
    /// thread, and return the file and any warnings. The caller saves the open
    /// chapter first. Throws with a message that says what to fix (a chapter
    /// whose file is missing, say).
    public func export(_ kind: ExportKind, to folder: URL) async throws -> ExportResult {
        guard let project else { throw QuillError.Io(message: "No book is open.") }
        exporting = true
        defer { exporting = false }
        let dest = folder.path
        return try await Task.detached { try project.export(kind: kind, destDir: dest) }.value
    }

    /// A chapter's earlier versions, newest first (#1299). Empty for a book
    /// with no history of its own.
    public func versions(of chapter: ChapterInfo) async throws -> [VersionInfo] {
        guard let project else { return [] }
        let index = chapter.index
        return try await Task.detached { try project.chapterVersions(index: index) }.value
    }

    /// A chapter's prose as it was at `version`, front matter hidden.
    public func text(of chapter: ChapterInfo, at version: VersionInfo) async throws -> String {
        guard let project else { return "" }
        let (index, rev) = (chapter.index, version.rev)
        return try await Task.detached { try project.chapterTextAt(index: index, rev: rev) }.value
    }

    /// A chapter's prose, with its front matter hidden.
    public func text(of chapter: ChapterInfo) throws -> String {
        guard let project else { return "" }
        return try project.chapterText(index: chapter.index)
    }
}
