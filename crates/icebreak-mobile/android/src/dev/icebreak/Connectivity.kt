package dev.icebreak

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities

/**
 * The phone's default network, followed for as long as the process lives, so
 * that connections move with it and downloads follow its cost while no
 * activity shows too.
 */
object Connectivity {
    private var watching = false

    /** Called on the main thread as each activity starts; registers once. */
    fun watch(context: Context) {
        if (watching) return
        watching = true
        val connectivity =
            context.getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
        val first = connectivity.activeNetwork
        cost(connectivity.isActiveNetworkMetered)
        if (first == null) link(false)
        connectivity.registerDefaultNetworkCallback(object : ConnectivityManager.NetworkCallback() {
            private var current = first

            override fun onAvailable(network: Network) {
                // Registering reports the network already there.
                if (network != current) {
                    current = network
                    link(true)
                }
            }

            override fun onCapabilitiesChanged(network: Network, caps: NetworkCapabilities) {
                cost(!caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED))
            }

            override fun onLost(network: Network) {
                current = null
                cost(true)
                link(false)
            }
        })
    }

    /** Whether the network is metered. */
    private external fun cost(restricted: Boolean)

    /** Whether there is a network: true again for each new one. */
    private external fun link(online: Boolean)
}
