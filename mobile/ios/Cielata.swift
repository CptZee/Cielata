import SwiftUI
import WebKit

@main
struct Cielata: App {
    var body: some Scene {
        WindowGroup {
            CatalogView()
                .ignoresSafeArea(.container)
                .preferredColorScheme(.dark)
        }
    }
}

struct CatalogView: UIViewRepresentable {
    func makeCoordinator() -> Navigation { Navigation() }

    func makeUIView(context: Context) -> WKWebView {
        let view = WKWebView()
        view.navigationDelegate = context.coordinator
        view.isOpaque = false
        view.backgroundColor = UIColor(red: 23/255, green: 21/255, blue: 31/255, alpha: 1)
        view.scrollView.contentInsetAdjustmentBehavior = .never
        if let page = Bundle.main.url(forResource: "index", withExtension: "html") {
            view.loadFileURL(page, allowingReadAccessTo: page.deletingLastPathComponent())
        }
        return view
    }

    func updateUIView(_ view: WKWebView, context: Context) {}

    final class Navigation: NSObject, WKNavigationDelegate {
        func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction,
                     decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
            let page = Bundle.main.url(forResource: "index", withExtension: "html")
            decisionHandler(action.request.url?.isFileURL == true && action.request.url == page ? .allow : .cancel)
        }
    }
}
