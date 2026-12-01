import QuillKit
import SwiftUI

/// The open project: its chapter list beside the selected chapter (#1234).
///
/// Folded, and on any standard iPhone, the horizontal size class is compact
/// and the split view collapses to one column: the list, or the chapter.
/// Unfolded, the Duo's inner screen is wide enough for both, so the list
/// stays beside the chapter (`.all`, `.balanced`) rather than sliding over it
/// the way it would on an iPad in portrait. Folding mid-sentence doesn't
/// rebuild the chapter: its text view belongs to ``AppState`` (see
/// ``ProseHost``), so it moves between layouts with its text, cursor,
/// selection, undo history, and keyboard intact. Half open and upright, the
/// chapter is a two-page spread instead (``BookSpreadView``, #1284).
struct ProjectView: View {
    @Environment(AppState.self) private var app
    @Environment(ProjectStore.self) private var store
    @Environment(\.horizontalSizeClass) private var sizeClass
    @State private var columns = NavigationSplitViewVisibility.all
    /// What a compact (folded) screen shows: a novel starts on its chapter
    /// list, a short story straight in its prose (#1247), with the scenes a
    /// back-swipe away.
    @State private var compactColumn = NavigationSplitViewColumn.sidebar

    var body: some View {
        // The reader sits under both layouts, so swapping them doesn't
        // restart it (it would read the hinge as moving again).
        ZStack {
            PostureReader { app.posture = $0 }
            if case .book = app.posture, let prose = app.prose {
                BookSpreadView(host: prose, bookTitle: store.info?.title ?? "")
                    .ignoresSafeArea(.container)
            } else {
                split
            }
        }
    }

    private var isLaptop: Bool {
        if case .laptop = app.posture { true } else { false }
    }

    /// The chapter list beside (or, compact, before) the chapter.
    private var split: some View {
        @Bindable var app = app
        let isStory = store.info?.form == .shortStory
        return NavigationSplitView(columnVisibility: $columns, preferredCompactColumn: $compactColumn) {
            Group {
                if isStory {
                    SceneSidebar(editor: app.prose?.editor)
                } else {
                    ChapterSidebar(selection: $app.selectedChapter)
                }
            }
            .navigationSplitViewColumnWidth(min: 260, ideal: 300, max: 360)
            .toolbar { ProjectToolbar() }
        } detail: {
            if let prose = app.prose {
                ChapterEditorView(host: prose)
            } else if let error = app.chapterError {
                ContentUnavailableView(
                    "Couldn't open the chapter", systemImage: "exclamationmark.triangle",
                    description: Text(error))
            } else {
                ContentUnavailableView("Choose a chapter", systemImage: "book")
            }
        }
        .navigationSplitViewStyle(.balanced)
        // Unfolding shows the list again even if it was hidden before.
        .onChange(of: sizeClass) { _, size in
            if size == .regular { columns = .all }
        }
        // Half open like a laptop (#1285), the list would slide over the
        // writing: put it away once a chapter is open, and again after one
        // is chosen from it (also when turning from the book spread, which
        // brings the split view back already sideways). It's back when the
        // phone opens flat.
        .onChange(of: isLaptop, initial: true) { _, laptop in
            columns = laptop && app.prose != nil ? .detailOnly : .all
        }
        .onChange(of: app.selectedChapter) {
            if isLaptop { columns = .detailOnly }
        }
        .task(id: store.url) {
            compactColumn = isStory ? .detail : .sidebar
        }
    }
}

/// The project-wide actions, on whichever list is showing: back to the
/// library, the bible and findings, and sync.
struct ProjectToolbar: ToolbarContent {
    @Environment(AppState.self) private var app
    @Environment(ProjectStore.self) private var store
    @State private var showingNotes = false

    var body: some ToolbarContent {
        ToolbarItem(placement: .topBarLeading) {
            Button("Projects", systemImage: "books.vertical") { app.closeProject() }
        }
        ToolbarItem(placement: .topBarTrailing) {
            Button("Bible & Findings", systemImage: "text.book.closed") { showingNotes = true }
                .sheet(isPresented: $showingNotes) { NotesView() }
        }
        ToolbarItem(placement: .topBarTrailing) {
            ExportMenu()
        }
        if store.remote != nil {
            ToolbarItem(placement: .topBarTrailing) {
                if store.pulling {
                    ProgressView()
                } else {
                    Button("Sync", systemImage: "arrow.triangle.2.circlepath") {
                        Task { await app.sync(.manual) }
                    }
                }
            }
            if store.deviceBranches && store.mainWaiting > 0 && !store.pulling {
                // Main has edits this phone's branch doesn't (#1364).
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Bring In Main", systemImage: "arrow.down.to.line") {
                        Task { await app.bringInMain() }
                    }
                }
            }
        }
    }
}

/// The chapter list, with a book picker for a series.
struct ChapterSidebar: View {
    @Environment(AppState.self) private var app
    @Environment(ProjectStore.self) private var store
    @Binding var selection: UInt32?

    var body: some View {
        List(selection: $selection) {
            if let info = store.info, info.books.count > 1 {
                Section {
                    Picker("Book", selection: bookBinding(info)) {
                        ForEach(info.books, id: \.index) { book in
                            Text(book.title).tag(book.index)
                        }
                    }
                }
            }
            Section {
                ForEach(store.chapters, id: \.index) { chapter in
                    ChapterRow(chapter: chapter)
                        .tag(chapter.index)
                }
            } footer: {
                ProjectFooter(words: store.info?.words)
            }
        }
        .navigationTitle(store.info?.title ?? "")
        .refreshable {
            await app.sync(.manual)
        }
    }

    private func bookBinding(_ info: ProjectInfo) -> Binding<UInt32> {
        Binding(
            get: { info.activeBook },
            set: { book in
                selection = nil
                store.selectBook(book)
            })
    }
}

/// A short story's scenes (#1247): each with its heading or first line, its
/// synopsis, and its status, live as the author types. Tapping one moves the
/// cursor to the scene's start. There are no chapter-level actions: a story
/// is one piece of prose.
struct SceneSidebar: View {
    @Environment(AppState.self) private var app
    @Environment(ProjectStore.self) private var store
    let editor: ChapterEditor?

    var body: some View {
        // Reading `revision` re-renders the list whenever the prose changes.
        let _ = editor?.revision
        let scenes = editor?.scenes() ?? []
        List {
            Section {
                ForEach(scenes, id: \.index) { scene in
                    Button {
                        app.reveal(scene)
                    } label: {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(scene.title)
                                .lineLimit(2)
                            if let synopsis = scene.synopsis {
                                Text(synopsis)
                                    .font(.subheadline)
                                    .foregroundStyle(.secondary)
                            }
                            Text(scene.status)
                                .font(.caption)
                                .foregroundStyle(.tertiary)
                        }
                    }
                    .tint(.primary)
                }
            } header: {
                Text("Scenes")
            } footer: {
                ProjectFooter(words: editor?.wordCount, category: editor?.lengthCategory)
            }
        }
        .navigationTitle(store.info?.title ?? "")
        .refreshable {
            await app.sync(.manual)
        }
    }
}

/// The word total (and a story's length category) and how the last sync went.
struct ProjectFooter: View {
    @Environment(AppState.self) private var app
    var words: UInt64?
    var category: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            if let words {
                Text([Format.words(words), category].compactMap { $0 }.joined(separator: " · "))
            }
            if let status = app.syncStatus {
                Text(status)
            }
        }
    }
}

struct ChapterRow: View {
    let chapter: ChapterInfo

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(chapter.title)
            HStack(spacing: 6) {
                Text(Format.words(chapter.words))
                if let status = chapter.status {
                    Text("·")
                    Text(status)
                }
            }
            .font(.caption)
            .foregroundStyle(.secondary)
        }
    }
}

/// The open chapter: its prose, editable, with a live word count.
struct ChapterEditorView: View {
    @Environment(AppState.self) private var app
    let host: ProseHost
    @State private var showingHistory = false

    var body: some View {
        ProseTextView(host: host)
            .aboveTheFold()
            .ignoresSafeArea(.container, edges: .bottom)
            .navigationTitle(host.editor.chapter.title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .status) {
                    WordCountLabel(editor: host.editor)
                }
            }
            .toolbarTitleMenu {
                if let error = host.editor.saveError {
                    Label(error, systemImage: "exclamationmark.triangle")
                }
            }
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button("TODO Markers", systemImage: "flag") { app.showingMarkers = true }
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Button("History", systemImage: "clock.arrow.circlepath") { showingHistory = true }
                }
            }
            .sheet(isPresented: $showingHistory) {
                ChapterHistoryView(host: host)
            }
            .sheet(isPresented: Bindable(app).showingMarkers) {
                MarkersView(current: host.editor)
            }
            .sheet(
                isPresented: Binding(
                    get: { app.lookup != nil }, set: { if !$0 { app.lookup = nil } })
            ) {
                if let (lookup, range) = app.lookup {
                    LookupSheet(lookup: lookup) { word in
                        host.place(word, over: range, expecting: lookup.selection)
                    }
                }
            }
    }
}

/// "1,204 words" ("1,204 words · short story" for a story), and a warning
/// when the last save failed.
struct WordCountLabel: View {
    let editor: ChapterEditor

    var body: some View {
        HStack(spacing: 4) {
            if editor.saveError != nil {
                Image(systemName: "exclamationmark.triangle.fill")
                    .foregroundStyle(.red)
                    .accessibilityLabel("Not saved")
            }
            // A short story names its length category, as on the desktop.
            Text([Format.words(editor.wordCount), editor.lengthCategory].compactMap { $0 }.joined(separator: " · "))
                .monospacedDigit()
        }
        .font(.footnote)
        .foregroundStyle(.secondary)
    }
}
