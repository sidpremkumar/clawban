import AppKit
import SwiftUI
import XCTest
@testable import Clawban

final class DesignSystemTests: XCTestCase {
    // MARK: Radii, Type Scale, and Zoom-Scaled Bar Heights

    func testRadiusAndTypeScaleTokens() {
        XCTAssertEqual(DS.Radius.sm, 4)
        XCTAssertEqual(DS.Radius.md, 6)
        XCTAssertEqual(DS.Radius.lg, 8)

        XCTAssertEqual(DS.TypeRole.allCases.count, 5)
        XCTAssertEqual(DS.TypeRole.title.pointSize, 14)
        XCTAssertEqual(DS.TypeRole.body.pointSize, 12.5)
        XCTAssertEqual(DS.TypeRole.meta.pointSize, 11)
        XCTAssertEqual(DS.TypeRole.mono.pointSize, 11)
        XCTAssertEqual(DS.TypeRole.mono.design, .monospaced)
        XCTAssertTrue(DS.TypeRole.mono.isTabular)
        XCTAssertEqual(DS.TypeRole.micro.pointSize, 10)
        XCTAssertEqual(DS.ButtonTier.allCases, [.primary, .secondary, .icon])
    }

    func testBarHeightsScaleWithUIZoom() {
        XCTAssertEqual(DS.BarHeight.telemetryStrip(scale: 1.0), 32, accuracy: 0.001)
        XCTAssertEqual(DS.BarHeight.workspaceHeader(scale: 1.0), 36, accuracy: 0.001)
        XCTAssertEqual(DS.BarHeight.sheetBar(scale: 1.0), 44, accuracy: 0.001)

        XCTAssertEqual(DS.BarHeight.telemetryStrip(scale: 1.5), 48, accuracy: 0.001)
        XCTAssertEqual(DS.BarHeight.workspaceHeader(scale: 1.5), 54, accuracy: 0.001)
        XCTAssertEqual(DS.BarHeight.sheetBar(scale: 1.5), 66, accuracy: 0.001)

        // Guard against invalid/tiny scales so bars never collapse.
        XCTAssertEqual(DS.BarHeight.workspaceHeader(scale: .nan), 36, accuracy: 0.001)
        XCTAssertEqual(DS.BarHeight.sheetBar(scale: 0.1), 44 * UIZoom.range.lowerBound, accuracy: 0.001)
    }

    @MainActor
    func testDSFontScalesUnderUIZoom() {
        defer { UserDefaults.standard.removeObject(forKey: UIZoom.key) }

        func measure(zoom: Double, role: DS.TypeRole) -> CGSize {
            UserDefaults.standard.set(zoom, forKey: UIZoom.key)
            let host = NSHostingView(rootView: UIZoomContainer {
                Text("CLW-1042").dsFont(role).fixedSize()
            })
            host.layoutSubtreeIfNeeded()
            return host.fittingSize
        }

        for role in DS.TypeRole.allCases {
            let base = measure(zoom: 1.0, role: role)
            let zoomed = measure(zoom: 1.5, role: role)
            XCTAssertGreaterThan(zoomed.width, base.width * 1.25, "role \(role) width should scale under UIZoom")
            XCTAssertGreaterThan(zoomed.height, base.height * 1.25, "role \(role) height should scale under UIZoom")
        }
    }

    // MARK: Existing Themes & WCAG AA Semantic Tokens

    func testClassicPaletteRemainsIntactWithSemanticTokens() {
        let classic = ThemePalette.classic
        XCTAssertEqual(classic.id, T3BuiltInThemes.classicID)
        XCTAssertEqual(classic.appearance, .dark)
        XCTAssertNil(T3BuiltInThemes.find("maple-warm-dark"), "No new Maple color theme preset should be registered")
        XCTAssertFalse(T3BuiltInThemes.all.contains { $0.id == "maple-warm-dark" })

        XCTAssertGreaterThanOrEqual(classic.amberTextColor.contrastRatio(against: classic.cardColor), 4.5)
        XCTAssertGreaterThanOrEqual(classic.amberTextColor.contrastRatio(against: classic.canvasColor), 4.5)
        XCTAssertGreaterThanOrEqual(classic.redTextColor.contrastRatio(against: classic.cardColor), 4.5)
        XCTAssertGreaterThanOrEqual(classic.redTextColor.contrastRatio(against: classic.canvasColor), 4.5)

        // Prominent amber CTA always uses dark ink (~5.8:1+ on Classic amber).
        let autoFg = classic.amberColor.contrastingForeground()
        XCTAssertLessThan(autoFg.relativeLuminance, 0.05)
        XCTAssertGreaterThanOrEqual(autoFg.contrastRatio(against: classic.amberColor), 4.5)
    }

    func testAllBuiltInThemesEnforceWCAGAAOnAmberAndRedText() {
        for preset in T3BuiltInThemes.all {
            for appearance in ThemeAppearance.allCases {
                let p = preset.palette(for: appearance)
                XCTAssertGreaterThanOrEqual(
                    p.amberColor.contrastRatio(against: p.cardColor), 4.5,
                    "\(preset.id) \(appearance) amber on card"
                )
                XCTAssertGreaterThanOrEqual(
                    p.redColor.contrastRatio(against: p.cardColor), 4.5,
                    "\(preset.id) \(appearance) red on card"
                )
                XCTAssertGreaterThanOrEqual(
                    p.amberTextColor.contrastRatio(against: p.cardColor), 4.5,
                    "\(preset.id) \(appearance) amberText on card"
                )
                XCTAssertGreaterThanOrEqual(
                    p.amberTextColor.contrastRatio(against: p.canvasColor), 4.5,
                    "\(preset.id) \(appearance) amberText on canvas"
                )
                XCTAssertGreaterThanOrEqual(
                    p.redTextColor.contrastRatio(against: p.cardColor), 4.5,
                    "\(preset.id) \(appearance) redText on card"
                )
                XCTAssertGreaterThanOrEqual(
                    p.redTextColor.contrastRatio(against: p.canvasColor), 4.5,
                    "\(preset.id) \(appearance) redText on canvas"
                )
            }
        }
    }

    func testSelectionAndFocusRingsAreNeutralInkNeverAmber() {
        let palettes = [ThemePalette.classic]
            + T3BuiltInThemes.all.flatMap { [$0.palette(for: .dark), $0.palette(for: .light)] }
        for p in palettes {
            // Selection fill: 10-14% alpha, neutral (max RGB channel delta < 0.05, never saturated amber)
            XCTAssertGreaterThanOrEqual(p.selectionFillColor.a, 0.09, "\(p.id) \(p.appearance)")
            XCTAssertLessThanOrEqual(p.selectionFillColor.a, 0.15, "\(p.id) \(p.appearance)")
            let fillSpread = max(p.selectionFillColor.r, p.selectionFillColor.g, p.selectionFillColor.b)
                - min(p.selectionFillColor.r, p.selectionFillColor.g, p.selectionFillColor.b)
            XCTAssertLessThan(fillSpread, 0.05, "\(p.id) \(p.appearance) selectionFill must be neutral ink")

            // Selection border: ~24% alpha, neutral
            XCTAssertEqual(p.selectionBorderColor.a, 0.24, accuracy: 0.02, "\(p.id) \(p.appearance)")
            let borderSpread = max(p.selectionBorderColor.r, p.selectionBorderColor.g, p.selectionBorderColor.b)
                - min(p.selectionBorderColor.r, p.selectionBorderColor.g, p.selectionBorderColor.b)
            XCTAssertLessThan(borderSpread, 0.05, "\(p.id) \(p.appearance) selectionBorder must be neutral ink")

            // Focus ring: neutral, never amber
            let focusSpread = max(p.focusRingColor.r, p.focusRingColor.g, p.focusRingColor.b)
                - min(p.focusRingColor.r, p.focusRingColor.g, p.focusRingColor.b)
            XCTAssertLessThan(focusSpread, 0.05, "\(p.id) \(p.appearance) focusRing must be neutral ink")
        }
    }

    // MARK: CanvasHTML Token Sync & Security

    func testCanvasHTMLTokensAndDerivedChartPalette() {
        let dark = T3BuiltInThemes.t3Default.palette(for: .dark)
        let light = T3BuiltInThemes.t3Default.palette(for: .light)

        let css = CanvasHTML.css(for: dark)
        XCTAssertTrue(css.contains(".card{background:var(--panel);border:1px solid var(--line);border-radius:8px;"))
        XCTAssertTrue(css.contains(".kpi{background:var(--panel);border:1px solid var(--line);border-radius:8px;"))
        XCTAssertTrue(css.contains("font-variant-numeric:tabular-nums"))
        XCTAssertTrue(css.contains(".badge{display:inline-block;font-size:11px;font-weight:600;padding:1px 7px;border-radius:4px;"))

        let darkPal = CanvasHTML.chartPalette(for: dark)
        let lightPal = CanvasHTML.chartPalette(for: light)
        XCTAssertEqual(darkPal.count, 8)
        XCTAssertEqual(lightPal.count, 8)
        XCTAssertEqual(darkPal[0], dark.blueColor.cssString)
        XCTAssertEqual(darkPal[2], dark.amberColor.cssString)
        XCTAssertNotEqual(darkPal, lightPal, "Chart palette must adapt to the active theme")

        let doc = CanvasHTML.document(for: "<div class=\"card\">hi</div>", palette: dark)
        XCTAssertTrue(doc.contains("var PAL=['\(darkPal[0])'"))
    }

    func testCanvasHTMLChartPaletteRejectsInjectedCustomThemeStrings() {
        let hostile = ThemePalette.fromT3Colors(
            id: "hostile",
            name: "Hostile",
            appearance: .dark,
            colors: [
                "canvas": "#111;}</style><script>alert(1)</script>",
                "accent": "'];alert(1);//",
                "error": "red'\"<script>",
                "warning": "orange);evil(",
            ]
        )
        let pal = CanvasHTML.chartPalette(for: hostile)
        let safePattern = try! NSRegularExpression(pattern: #"^(#[0-9A-F]{6}|rgba\(\d+,\d+,\d+,[0-9.]+\))$"#)
        for entry in pal {
            let range = NSRange(entry.startIndex..., in: entry)
            XCTAssertNotNil(safePattern.firstMatch(in: entry, range: range), "Unsafe palette token: \(entry)")
        }
        let doc = CanvasHTML.document(for: "<p>safe</p>", palette: hostile)
        XCTAssertFalse(doc.contains("alert(1)"))
        XCTAssertFalse(doc.contains("evil("))
    }

    // MARK: Shared Chrome & Helper Rendering Smoke Test

    @MainActor
    func testSharedPrimitivesLayoutCleanly() {
        let column = BoardColumn(name: "In Progress", role: .inProgress)
        let agent = CardAgent(
            threadID: "t1", link: nil, status: .waiting, pendingRequestCount: 1,
            branch: nil, pullRequests: [], startedAt: .now, updatedAt: .now
        )
        let sample = UIZoomContainer {
            VStack(spacing: 8) {
                WorkspaceHeader {
                    HStack(spacing: 6) {
                        ColumnBlock(column: column)
                        Text("Bridge").dsFont(.title)
                        MonoBadge(text: "42ms")
                    }
                } trailing: {
                    Button("Run") {}.buttonStyle(ActionButtonStyle(tier: .primary))
                }
                HStack(spacing: 6) {
                    AgentPill(agent: agent, awaitingUser: true)
                    AgentOpenIconButton(runtime: .t3) {}
                    Button("Secondary") {}.buttonStyle(ActionButtonStyle(tier: .secondary))
                    Button("Legacy") {}.buttonStyle(CardButtonStyle(prominent: true))
                }
                SheetChrome(
                    title: "New Board",
                    systemImage: "square.grid.2x2",
                    subtitle: "Create a workspace.",
                    onCancel: {},
                    primaryTitle: "Create",
                    onPrimary: {}
                ) {
                    Text("Body").dsFont(.body).padding(12)
                }
            }
            .frame(width: 480, height: 320)
        }
        let host = NSHostingView(rootView: sample)
        host.layoutSubtreeIfNeeded()
        XCTAssertGreaterThan(host.fittingSize.width, 0)
        XCTAssertGreaterThan(host.fittingSize.height, 0)
    }

    // MARK: S6 Settings Category Partition & Deep-Link Coverage

    func testSettingsCategoriesPartitionAllSettingsSections() {
        XCTAssertEqual(SettingsCategory.allCases.count, 9)
        var covered = Set<SettingsSection>()
        for category in SettingsCategory.allCases {
            XCTAssertFalse(category.title.isEmpty)
            XCTAssertFalse(category.symbol.isEmpty)
            XCTAssertFalse(category.subtitle.isEmpty)
            XCTAssertFalse(category.sections.isEmpty)
            for section in category.sections {
                XCTAssertEqual(SettingsCategory.category(for: section), category)
                XCTAssertTrue(covered.insert(section).inserted, "Duplicate section \(section) across categories")
            }
        }
        XCTAssertEqual(covered, Set(SettingsSection.allCases))
        for kind in IntegrationStatus.Kind.allCases {
            let section = SettingsSection(kind)
            let category = SettingsCategory.category(for: section)
            XCTAssertTrue(category.sections.contains(section))
        }
    }
}
