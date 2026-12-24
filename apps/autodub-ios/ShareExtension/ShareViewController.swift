import Foundation
import UIKit
import UniformTypeIdentifiers

final class ShareViewController: UIViewController {
    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        extractAndOpenMainApp()
    }

    private func extractAndOpenMainApp() {
        guard let item = extensionContext?.inputItems.first as? NSExtensionItem,
              let attachments = item.attachments
        else {
            finish()
            return
        }

        for provider in attachments {
            if provider.hasItemConformingToTypeIdentifier(UTType.url.identifier) {
                provider.loadItem(forTypeIdentifier: UTType.url.identifier, options: nil) { [weak self] data, _ in
                    let str = (data as? URL)?.absoluteString ?? ""
                    self?.dispatchToMainApp(urlStr: str)
                }
                return
            }
            if provider.hasItemConformingToTypeIdentifier(UTType.plainText.identifier) {
                provider.loadItem(forTypeIdentifier: UTType.plainText.identifier, options: nil) { [weak self] data, _ in
                    let str = (data as? String) ?? ""
                    self?.dispatchToMainApp(urlStr: str)
                }
                return
            }
        }
        finish()
    }

    private func dispatchToMainApp(urlStr: String) {
        DispatchQueue.main.async { [weak self] in
            let trimmed = urlStr.trimmingCharacters(in: .whitespacesAndNewlines)
            if !trimmed.isEmpty {
                UserDefaults(suiteName: "group.one.d3s.autodub")?.set(trimmed, forKey: "pendingYouTubeURL")
                if let enc = trimmed.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed),
                   let appUrl = URL(string: "autodub://watch?url=\(enc)")
                {
                    var responder: UIResponder? = self
                    while let r = responder {
                        if let app = r as? UIApplication {
                            app.open(appUrl, options: [:], completionHandler: nil)
                            break
                        }
                        responder = r.next
                    }
                }
            }
            self?.finish()
        }
    }

    private func finish() {
        extensionContext?.completeRequest(returningItems: nil, completionHandler: nil)
    }
}
