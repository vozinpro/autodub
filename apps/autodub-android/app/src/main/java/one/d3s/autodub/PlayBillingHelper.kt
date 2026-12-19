package one.d3s.autodub

import android.app.Activity
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.widget.Toast
import com.android.billingclient.api.BillingClient
import com.android.billingclient.api.BillingClientStateListener
import com.android.billingclient.api.BillingFlowParams
import com.android.billingclient.api.BillingResult
import com.android.billingclient.api.ConsumeParams
import com.android.billingclient.api.PendingPurchasesParams
import com.android.billingclient.api.Purchase
import com.android.billingclient.api.PurchasesUpdatedListener
import com.android.billingclient.api.QueryProductDetailsParams
import one.d3s.autodub.ffi.AutoDubCore

/**
 * Play-Store-compliant consumable tipping helper ("Buy me a coffee" via Google Play Billing).
 * Product IDs to configure in Play Console -> Monetize -> In-app products:
 * - coffee_2 ($2)
 * - coffee_5 ($5)
 * - coffee_10 ($10)
 */
object PlayBillingHelper : PurchasesUpdatedListener {
    private var client: BillingClient? = null
    private var appCtx: Context? = null
    private val mainHandler = Handler(Looper.getMainLooper())

    private fun productIdForAmount(amountUsd: Int): String = when (amountUsd) {
        2 -> "coffee_2"
        5 -> "coffee_5"
        10 -> "coffee_10"
        else -> "coffee_2"
    }

    private fun ensureClient(context: Context): BillingClient {
        appCtx = context.applicationContext
        val existing = client
        if (existing != null) return existing

        val pendingParams = PendingPurchasesParams.newBuilder()
            .enableOneTimeProducts()
            .build()
        val created = BillingClient.newBuilder(context.applicationContext)
            .setListener(this)
            .enablePendingPurchases(pendingParams)
            .build()
        client = created
        return created
    }

    fun launchTip(activity: Activity, amountUsd: Int) {
        val bc = ensureClient(activity)
        val productId = productIdForAmount(amountUsd)
        AutoDubCore.analyticsTrack(
            "donate_click",
            mapOf("platform" to "android_play", "amount_usd" to amountUsd, "product_id" to productId)
        )

        if (!bc.isReady) {
            bc.startConnection(object : BillingClientStateListener {
                override fun onBillingSetupFinished(result: BillingResult) {
                    if (result.responseCode == BillingClient.BillingResponseCode.OK) {
                        queryAndLaunch(activity, bc, productId)
                    } else {
                        showToast(PrefsStore.strings().playBillingPending)
                    }
                }

                override fun onBillingServiceDisconnected() {}
            })
        } else {
            queryAndLaunch(activity, bc, productId)
        }
    }

    private fun queryAndLaunch(activity: Activity, bc: BillingClient, productId: String) {
        val products = listOf(
            QueryProductDetailsParams.Product.newBuilder()
                .setProductId(productId)
                .setProductType(BillingClient.ProductType.INAPP)
                .build()
        )
        val params = QueryProductDetailsParams.newBuilder()
            .setProductList(products)
            .build()

        bc.queryProductDetailsAsync(params) { result, detailsList ->
            val details = detailsList.firstOrNull()
            if (result.responseCode != BillingClient.BillingResponseCode.OK || details == null) {
                showToast(PrefsStore.strings().playBillingPending)
                return@queryProductDetailsAsync
            }
            val flowParams = BillingFlowParams.newBuilder()
                .setProductDetailsParamsList(
                    listOf(
                        BillingFlowParams.ProductDetailsParams.newBuilder()
                            .setProductDetails(details)
                            .build()
                    )
                )
                .build()
            mainHandler.post {
                bc.launchBillingFlow(activity, flowParams)
            }
        }
    }

    override fun onPurchasesUpdated(result: BillingResult, purchases: MutableList<Purchase>?) {
        if (result.responseCode != BillingClient.BillingResponseCode.OK || purchases == null) return
        val bc = client ?: return
        for (p in purchases) {
            if (p.purchaseState == Purchase.PurchaseState.PURCHASED) {
                val consumeParams = ConsumeParams.newBuilder()
                    .setPurchaseToken(p.purchaseToken)
                    .build()
                bc.consumeAsync(consumeParams) { consumeRes, _ ->
                    if (consumeRes.responseCode == BillingClient.BillingResponseCode.OK) {
                        AutoDubCore.analyticsTrack(
                            "play_tip_success",
                            mapOf("product_id" to (p.products.firstOrNull() ?: "coffee"))
                        )
                        showToast(PrefsStore.strings().thankYouTip)
                    }
                }
            }
        }
    }

    private fun showToast(msg: String) {
        val ctx = appCtx ?: return
        mainHandler.post {
            Toast.makeText(ctx, msg, Toast.LENGTH_LONG).show()
        }
    }
}
