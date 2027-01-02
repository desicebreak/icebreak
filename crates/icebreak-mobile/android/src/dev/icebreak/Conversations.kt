package dev.icebreak

import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Person
import android.app.RemoteInput
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.BitmapShader
import android.graphics.Shader
import android.graphics.drawable.Icon
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.util.Log
import dev.icebreak.mobile.R

/**
 * The messages' notifications, one for each conversation with what was said
 * in it, answered and marked read from where they are. Rust decides what
 * notifies and hears the answers (`android_talks.rs`); see
 * docs/client/background.md.
 */
object Conversations {
    /** What one holds. The words are the person's language's, in [Words]' order. */
    private class Talk(val place: String?, val messages: ArrayDeque<Said> = ArrayDeque())

    private class Said(val text: String, val at: Long, val author: Person?)

    /** As `android_talks.rs` orders them. */
    private class Words(val all: Array<String>) {
        val channel get() = all[0]
        val quietChannel get() = all[1]
        val reply get() = all[2]
        val read get() = all[3]
        val you get() = all[4]
        val unsent get() = all[5]
    }

    private const val TAG = "icebreak"
    private const val CHANNEL = "messages"
    private const val QUIET = "messages-quiet"
    private const val GROUP = "messages"
    private const val SUMMARY = "icebreak:messages"
    private const val NOTIFICATION = 7104
    private const val MOST = 8
    private val ICON = R.drawable.ic_stat_icebreak

    const val REPLY = "dev.icebreak.talk.REPLY"
    const val READ = "dev.icebreak.talk.READ"
    const val ROOM = "dev.icebreak.talk.ROOM"
    const val TEXT = "dev.icebreak.talk.TEXT"
    private const val WORDS = "dev.icebreak.talk.WORDS"

    @SuppressLint("StaticFieldLeak") // The application's, which lives as long as the process.
    private lateinit var context: Context
    private val main = Handler(Looper.getMainLooper())

    // Read and written on the main thread alone.
    private val talks = HashMap<String, Talk>()

    fun attach(application: Context) {
        context = application
    }

    private val manager get() = context.getSystemService(NotificationManager::class.java)

    /** A message in [room]. [pixels] is its author's picture as ARGB, or empty. */
    @JvmStatic
    fun show(
        room: String,
        author: String,
        place: String,
        text: String,
        pixels: IntArray,
        width: Int,
        quiet: Boolean,
        words: Array<String>,
    ) {
        val picture = if (pixels.isEmpty()) null else round(pixels, width)
        main.post {
            // A dismissed one starts anew.
            if (talks[room] != null && !showing(room)) talks.remove(room)
            val talk = talks.getOrPut(room) { Talk(place.ifEmpty { null }) }
            val person = Person.Builder().setName(author).setKey("$room/$author")
            picture?.let { person.setIcon(Icon.createWithBitmap(it)) }
            say(talk, Said(text, System.currentTimeMillis(), person.build()))
            post(room, talk, picture, quiet, false, Words(words))
        }
    }

    /** [room] was read, here or on another device. */
    @JvmStatic
    fun read(room: String) {
        main.post { take(room) }
    }

    private fun showing(room: String) = manager.activeNotifications.any { it.tag == room }

    private fun say(talk: Talk, said: Said) {
        talk.messages.addLast(said)
        if (talk.messages.size > MOST) talk.messages.removeFirst()
    }

    private fun take(room: String) {
        talks.remove(room)
        manager.cancel(room, NOTIFICATION)
        // A summary with nothing under it would stay as an empty notification.
        if (manager.activeNotifications.none { it.notification.group == GROUP && it.tag != SUMMARY && it.tag != room }) {
            manager.cancel(SUMMARY, NOTIFICATION)
        }
    }

    /** [again] is for what the person did themselves, which makes no sound. */
    private fun post(room: String, talk: Talk, picture: Bitmap?, quiet: Boolean, again: Boolean, words: Words) {
        channels(words)
        val style = Notification.MessagingStyle(Person.Builder().setName(words.you).build())
        talk.place?.let { style.setConversationTitle(it).setGroupConversation(true) }
        for (said in talk.messages) {
            style.addMessage(Notification.MessagingStyle.Message(said.text, said.at, said.author))
        }
        val channel = if (quiet) QUIET else CHANNEL
        val builder = Notification.Builder(context, channel)
            .setSmallIcon(ICON)
            .setStyle(style)
            .setCategory(Notification.CATEGORY_MESSAGE)
            .setContentIntent(open(room))
            .setAutoCancel(true)
            .setOnlyAlertOnce(again)
            .setGroup(GROUP)
            .setGroupAlertBehavior(Notification.GROUP_ALERT_CHILDREN)
            .setShowWhen(true)
            .addAction(reply(room, words))
            .addAction(markRead(room, words))
        picture?.let { builder.setLargeIcon(it) }
        val summary = Notification.Builder(context, channel)
            .setSmallIcon(ICON)
            .setGroup(GROUP)
            .setGroupSummary(true)
            .setGroupAlertBehavior(Notification.GROUP_ALERT_CHILDREN)
            .setAutoCancel(true)
            .build()
        try {
            manager.notify(room, NOTIFICATION, builder.build())
            manager.notify(SUMMARY, NOTIFICATION, summary)
        } catch (error: RuntimeException) {
            Log.w(TAG, "a message's notification could not show", error)
        }
    }

    private fun channels(words: Words) {
        // High shows over what's on screen, as a message's does elsewhere;
        // what the person set in the system's settings stands.
        val loud = NotificationChannel(CHANNEL, words.channel, NotificationManager.IMPORTANCE_HIGH)
        loud.enableVibration(true)
        val quiet = NotificationChannel(QUIET, words.quietChannel, NotificationManager.IMPORTANCE_LOW)
        manager.createNotificationChannels(listOf(loud, quiet))
    }

    private fun open(room: String): PendingIntent {
        val intent = Intent(context, IcebreakActivity::class.java)
            .setAction(Intent.ACTION_MAIN)
            .setData(uri(room))
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            .putExtra(ROOM, room)
        return PendingIntent.getActivity(
            context, 0, intent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
    }

    /** Tells one conversation's intents from another's, which extras don't. */
    private fun uri(room: String): Uri = Uri.fromParts("icebreak-talk", room, null)

    private fun press(action: String, room: String, words: Words, mutable: Int): PendingIntent {
        val intent = Intent(context, ConversationActions::class.java)
            .setAction(action)
            .setData(uri(room))
            .putExtra(ROOM, room)
            .putExtra(WORDS, words.all)
        return PendingIntent.getBroadcast(context, 0, intent, mutable or PendingIntent.FLAG_UPDATE_CURRENT)
    }

    private fun reply(room: String, words: Words): Notification.Action {
        // The system writes the answer into the intent.
        val mutable = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0
        val action = Notification.Action.Builder(
            Icon.createWithResource(context, ICON), words.reply, press(REPLY, room, words, mutable),
        )
            .addRemoteInput(RemoteInput.Builder(TEXT).setLabel(words.reply).build())
            .setAllowGeneratedReplies(true)
            .setSemanticAction(Notification.Action.SEMANTIC_ACTION_REPLY)
        // Nobody answers in the owner's name from a locked phone.
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) action.setAuthenticationRequired(true)
        return action.build()
    }

    private fun markRead(room: String, words: Words): Notification.Action =
        Notification.Action.Builder(
            Icon.createWithResource(context, ICON), words.read,
            press(READ, room, words, PendingIntent.FLAG_IMMUTABLE),
        ).setSemanticAction(Notification.Action.SEMANTIC_ACTION_MARK_AS_READ).build()

    /** A button was pressed, in a process that may have just started for it. */
    fun pressed(application: Context, intent: Intent) {
        if (!::context.isInitialized) context = application
        val room = intent.getStringExtra(ROOM) ?: return
        val words = intent.getStringArrayExtra(WORDS)?.let(::Words) ?: return
        if (intent.action == READ) {
            take(room)
            hand { marked(room) }
            return
        }
        val text = RemoteInput.getResultsFromIntent(intent)?.getCharSequence(TEXT)?.toString()
        if (text.isNullOrBlank()) return
        val sent = hand { answered(room, text) }
        // Shown with the answer under it: until then the system shows it being
        // sent, and keeps it from going.
        val talk = talks.getOrPut(room) { Talk(null) }
        say(talk, Said(if (sent) text else "$text\n${words.unsent}", System.currentTimeMillis(), null))
        post(room, talk, null, true, true, words)
        if (sent) MessageService.pumpHost()
    }

    /** False with no Icebreak running in this process to hear it. */
    private fun hand(tell: () -> Boolean): Boolean = try {
        tell()
    } catch (error: UnsatisfiedLinkError) {
        false
    }

    private fun round(pixels: IntArray, width: Int): Bitmap {
        val square = Bitmap.createBitmap(pixels, width, pixels.size / width, Bitmap.Config.ARGB_8888)
        val side = minOf(square.width, square.height)
        val round = Bitmap.createBitmap(side, side, Bitmap.Config.ARGB_8888)
        val paint = Paint(Paint.ANTI_ALIAS_FLAG)
        paint.shader = BitmapShader(square, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP)
        Canvas(round).drawCircle(side / 2f, side / 2f, side / 2f, paint)
        return round
    }

    @JvmStatic
    private external fun answered(room: String, text: String): Boolean

    @JvmStatic
    private external fun marked(room: String): Boolean
}

/** Hears the buttons of [Conversations]' notifications. */
class ConversationActions : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        Conversations.pressed(context.applicationContext, intent)
    }
}
