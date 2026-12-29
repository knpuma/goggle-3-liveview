import SwiftUI

struct PilotProfilesView: View {
    @ObservedObject var model: MultiModel
    @Environment(\.dismiss) private var dismiss
    @State private var draft: PilotProfile
    @State private var saved = false
    @State private var confirmDelete = false

    init(model: MultiModel) {
        self.model = model
        _draft = State(initialValue: PilotProfile(title: "", pilots: model.slots.map(\.pilot)))
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            HStack {
                Label(tr("Perfiles de pilotos", "Pilot profiles"), systemImage: "person.2")
                    .font(.title2.bold()).foregroundStyle(.mint)
                Spacer()
                Menu(tr("Cargar perfil", "Load profile")) {
                    Button(tr("Nuevo con pilotos actuales", "New from current pilots")) {
                        draft = PilotProfile(title: "", pilots: model.slots.map(\.pilot))
                    }
                    ForEach(model.profiles) { profile in
                        Button(profile.title) { draft = profile }
                    }
                }.fixedSize()
            }
            TextField(tr("Nombre del perfil", "Profile name"), text: $draft.title).textFieldStyle(
                .roundedBorder)
            ForEach(0..<4, id: \.self) { i in
                HStack(spacing: 12) {
                    Text("\(i + 1)").font(.headline.monospacedDigit()).foregroundStyle(
                        draft.pilots[i].color.tint)
                    TextField(tr("Piloto", "Pilot") + " \(i + 1)", text: $draft.pilots[i].name)
                    Circle().fill(draft.pilots[i].color.tint).frame(width: 10, height: 10)
                    Picker(
                        tr("Color del piloto", "Pilot color") + " \(i + 1)", selection: $draft.pilots[i].color
                    ) {
                        ForEach(PilotColor.allCases, id: \.self) { color in
                            Text(color.title).tag(color)
                        }
                    }.labelsHidden().frame(width: 110)
                    Button {
                        draft.pilots.swapAt(i, i - 1)
                    } label: {
                        Image(systemName: "arrow.up")
                    }
                    .disabled(i == 0).accessibilityLabel(tr("Subir piloto", "Move pilot up") + " \(i + 1)")
                    Button {
                        draft.pilots.swapAt(i, i + 1)
                    } label: {
                        Image(systemName: "arrow.down")
                    }
                    .disabled(i == 3).accessibilityLabel(tr("Bajar piloto", "Move pilot down") + " \(i + 1)")
                }
            }
            Text(
                tr(
                    "Las posiciones 1–4 corresponden al mosaico. Al aplicar un perfil, selecciona manualmente cada fuente, también en futuros inicios.",
                    "Positions 1–4 match the grid. After applying a profile, select each input manually, including next time the app starts."
                )
            )
            .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            Toggle(
                tr("Selección manual de nuevas DJI", "Select new DJI goggles manually"),
                isOn: $model.manualSources
            )
            .disabled(!model.canApplyProfile)
            if !model.canApplyProfile {
                Text(
                    tr(
                        "Desconecta los canales y espera a que se guarden los archivos para aplicar un perfil.",
                        "Disconnect channels and wait for files to finish saving before applying a profile.")
                )
                .foregroundStyle(.orange).font(.caption)
            }
            HStack {
                if model.profiles.contains(where: { $0.id == draft.id }) {
                    Button(role: .destructive) {
                        confirmDelete = true
                    } label: {
                        Image(systemName: "trash")
                    }
                    .accessibilityLabel(tr("Eliminar perfil", "Delete profile"))
                }
                if saved { Text(tr("Guardado", "Saved")).foregroundStyle(.mint).font(.caption) }
                Spacer()
                Button(tr("Cerrar", "Close")) { dismiss() }.keyboardShortcut(.cancelAction)
                Button(tr("Guardar", "Save")) {
                    model.saveProfile(draft)
                    saved = true
                }.disabled(!draft.valid)
                Button(tr("Guardar y aplicar", "Save and apply")) {
                    if model.applyProfile(draft) {
                        model.saveProfile(draft)
                        dismiss()
                    }
                }.disabled(!draft.valid || !model.canApplyProfile)
            }
        }
        .onChange(of: draft) { saved = false }
        .confirmationDialog(
            tr("¿Eliminar este perfil?", "Delete this profile?"), isPresented: $confirmDelete
        ) {
            Button(tr("Eliminar", "Delete"), role: .destructive) {
                model.removeProfile(draft.id)
                draft = PilotProfile(title: "", pilots: model.slots.map(\.pilot))
            }
        }
        .padding(24).frame(width: 570)
    }
}

struct SessionReport: View {
    @ObservedObject var model: MultiModel
    @Environment(\.dismiss) private var dismiss
    @State private var status = ""

    var body: some View {
        TimelineView(.periodic(from: .now, by: 1)) { _ in
            let rows = model.sessions.map { ($0, $0.meter.read()) }
            VStack(alignment: .leading, spacing: 16) {
                Label(tr("Informe de sesión", "Session report"), systemImage: "chart.bar.xaxis")
                    .font(.title2.bold()).foregroundStyle(.mint)
                Text(explanation).font(.callout).foregroundStyle(.secondary).fixedSize(
                    horizontal: false, vertical: true)
                ScrollView {
                    if rows.isEmpty {
                        Text(tr("No hay conexiones registradas.", "No connections recorded.")).padding()
                    }
                    ForEach(rows, id: \.0.id) { row in
                        VStack(alignment: .leading, spacing: 6) {
                            Text(title(row.0)).font(.headline).foregroundStyle(row.0.pilot.color.tint)
                            Text(details(row.1)).font(.callout.monospacedDigit())
                        }.frame(maxWidth: .infinity, alignment: .leading).padding(12)
                            .background(.white.opacity(0.06), in: RoundedRectangle(cornerRadius: 10))
                    }
                }.textSelection(.enabled)
                HStack {
                    Text(status).font(.caption).lineLimit(1).help(status)
                    Spacer()
                    Button(tr("Guardar TXT", "Save TXT")) { save(rows) }.disabled(rows.isEmpty)
                    Button(tr("Cerrar", "Close")) { dismiss() }.keyboardShortcut(.cancelAction)
                }
            }
        }.padding(24).frame(width: 650, height: 450)
    }

    private var explanation: String {
        tr(
            "Una fila por conexión desde el inicio de la app. Un corte es una pausa de 3 s o más sin vídeo decodificado o un final inesperado tras recibir imagen. Los FPS medios incluyen las pausas. Los descartes de vista previa y del MP4 individual son locales y no indican pérdidas de radio.",
            "One row per connection since launch. An interruption is a gap of at least 3 s without decoded video or an unexpected end after video began. Average FPS includes gaps. Preview and individual MP4 drops are local and do not measure radio losses."
        )
    }

    private func title(_ session: PilotSession) -> String {
        let start = session.started.formatted(date: .abbreviated, time: .standard)
        return "\(session.channel + 1) · \(session.pilot.name) · \(start)"
            + (session.demo ? " · DEMO" : "")
    }

    private func details(_ state: SessionMeter.State) -> String {
        let fps = state.averageFPS.map { String(format: "%.1f", $0) } ?? "—"
        var text = tr(
            "Decodificados: \(state.decoded) · \(fps) FPS · Cortes: \(state.interruptions)\nDescartados en vista previa: \(state.previewDropped) · En MP4: \(state.recordingDropped)",
            "Decoded: \(state.decoded) · \(fps) FPS · Interruptions: \(state.interruptions)\nPreview drops: \(state.previewDropped) · MP4 drops: \(state.recordingDropped)"
        )
        for (index, laps) in (state.completedHeats + [state.laps]).enumerated() where !laps.isEmpty {
            text += "\n" + tr("Manga \(index + 1)", "Heat \(index + 1)") + " · "
            text += (state.externalHeats.contains(index) ? tr("Externo", "External") : "Manual") + " · "
            text += laps.enumerated().map { "#\($0.offset + 1) " + String(format: "%.3f s", $0.element) }
                .joined(separator: "  ·  ")
        }
        return text
    }

    private func save(_ rows: [(PilotSession, SessionMeter.State)]) {
        do {
            let url = try Media.directory().appendingPathComponent(
                "FPV-Studio-\(UUID().uuidString.prefix(8)).txt")
            let text = ([explanation] + rows.map { title($0.0) + "\n" + details($0.1) }).joined(
                separator: "\n\n")
            try text.write(to: url, atomically: true, encoding: .utf8)
            status = tr("Guardado", "Saved") + " · " + url.lastPathComponent
            NSWorkspace.shared.activateFileViewerSelecting([url])
        } catch { status = error.localizedDescription }
    }
}

struct DiskStatus: View {
    @ObservedObject var model: MultiModel
    @State private var free: Int64?
    @AppStorage("recordingCodec") private var codec = RecordingCodec.avc
    @AppStorage("recordingQuality") private var quality = RecordingQuality.standard
    var compact = false

    var body: some View {
        TimelineView(.periodic(from: .now, by: 1)) { _ in
            if let free {
                let info = model.diskEstimate(
                    available: free, profile: RecordingProfile(codec: codec, quality: quality))
                Label(compact ? "≈ " + info.duration : info.summary, systemImage: "internaldrive")
                    .foregroundStyle(info.seconds < 300 ? Color.orange : .secondary)
                    .font(.caption.monospacedDigit()).help(info.summary).accessibilityLabel(info.summary)
            } else if !compact {
                Text(tr("Espacio libre no disponible", "Free space unavailable")).font(.caption)
            }
        }.task {
            while !Task.isCancelled {
                free = await Task.detached(priority: .utility) { DiskEstimate.freeBytes() }.value
                do { try await Task.sleep(for: .seconds(10)) } catch { break }
            }
        }
    }
}
