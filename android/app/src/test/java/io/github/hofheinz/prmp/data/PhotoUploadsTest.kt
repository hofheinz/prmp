package io.github.hofheinz.prmp.data

import android.Manifest
import android.app.job.JobScheduler
import android.content.ContentProvider
import android.content.ContentValues
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.Looper
import android.provider.MediaStore
import androidx.test.core.app.ApplicationProvider
import io.github.hofheinz.prmp.PrmpApp
import io.github.hofheinz.prmp.api.PinnedTrustManager
import java.io.ByteArrayInputStream
import java.security.MessageDigest
import java.time.Duration
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CopyOnWriteArrayList
import kotlinx.coroutines.launch
import mockwebserver3.Dispatcher
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import mockwebserver3.RecordedRequest
import okhttp3.tls.HandshakeCertificates
import okhttp3.tls.HeldCertificate
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** The key in the code of the made-up computer. */
private const val KEY = "00112233445566778899aabbccddeeff"

/** Android's list of photos, made up: [photos] with their contents. */
private class Gallery : ContentProvider() {
    val photos = LinkedHashMap<Long, Pair<PhonePhoto, ByteArray>>()

    override fun onCreate() = true
    override fun query(uri: Uri, projection: Array<String>?, selection: String?, args: Array<String>?, order: String?): Cursor =
        MatrixCursor(projection!!).apply {
            for ((p, _) in photos.values) addRow(arrayOf<Any?>(p.id, p.name, p.path, p.added, p.modified, p.size, p.taken))
        }
    override fun getType(uri: Uri) = "image/jpeg"
    override fun insert(uri: Uri, values: ContentValues?): Uri? = error("the app does not write")
    override fun delete(uri: Uri, selection: String?, args: Array<String>?): Int = error("the app deletes nothing")
    override fun update(uri: Uri, values: ContentValues?, selection: String?, args: Array<String>?): Int = error("the app does not write")
}

/** Photos of this device on their way to a player, and to a computer. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class PhotoUploadsTest {
    private val app get() = ApplicationProvider.getApplicationContext<PrmpApp>()
    private val sender by lazy { PhotoSender(app) { list } }
    private val uploads by lazy { PhotoUploads(app, app.repository, app.scope, sender) }
    /** (This computer has no address that the app takes for one nearby.) */
    private val handover by lazy { PhotoHandover(app, app.scope, sender, uploads) { host -> LocalNetwork.Way(null).takeIf { host == "127.0.0.1" } } }

    /** Changes when Android makes its list of photos anew. */
    private var list = "1"
    private val cert = HeldCertificate.Builder().commonName("prmp").build()
    private val server = MockWebServer()
    private lateinit var gallery: Gallery

    /** What the player has got, by SHA-256: its name and time as sent, and its bytes. */
    private val stored: MutableMap<String, Triple<String?, String?, ByteArray>> = ConcurrentHashMap<String, Triple<String?, String?, ByteArray>>()
    private val asked = CopyOnWriteArrayList<String>()

    /** What this device said about itself to the computer. */
    private val told = CopyOnWriteArrayList<String>()

    /** The version of the interface that the computer speaks. */
    @Volatile private var version = 2

    /** What the player answers to a photo: an error, for some of them. */
    @Volatile private var refuse: (name: String?) -> Pair<Int, String>? = { null }

    @Before
    fun start() {
        gallery = Robolectric.buildContentProvider(Gallery::class.java).create("media").get()
        server.useHttps(HandshakeCertificates.Builder().heldCertificate(cert).build().sslSocketFactory())
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                val path = request.url.encodedPath
                asked += "${request.method} ${path.substringAfter("/photos").substringBeforeLast('/')}"
                return when {
                    request.headers["Authorization"] !in setOf("Bearer token", "Bearer $KEY") ->
                        MockResponse.Builder().code(401).body("""{"error": "unauthorized", "message": "made up"}""").build()
                    path.endsWith("/status") -> json("""{"server": {"name": "anna", "version": "$version", "api_version": $version}}""")
                    path.endsWith("/phone") -> {
                        told += request.body!!.utf8()
                        MockResponse.Builder().code(204).build()
                    }
                    path.endsWith("/photos/uploads/known") -> {
                        val there = stored.values.map { (_, _, b) -> print(b) }
                        val all = Regex("[0-9]+-[0-9a-f]{32}").findAll(request.body!!.utf8()).map { it.value }
                        json("""{"known": [${all.filter { it in there }.joinToString { "{\"fingerprint\": \"$it\", \"file\": null}" }}]}""")
                    }
                    "/photos/uploads/" in path -> {
                        val name = request.url.queryParameter("name")
                        refuse(name)?.let { (status, code) ->
                            return MockResponse.Builder().code(status).body("""{"error": "$code", "message": "made up"}""").build()
                        }
                        stored[path.substringAfterLast('/')] = Triple(name, request.url.queryParameter("taken"), request.body!!.toByteArray())
                        json("""{"file": "Phone/2026-07/$name", "stored": true}""")
                    }
                    else -> json("""{"photos": 0}""")
                }
            }
        }
        server.start()
        val pin = PinnedTrustManager.fingerprint(cert.certificate.encoded)
        app.repository.activate(ServerConfig("127.0.0.1", server.port, pin, Token("token"), deviceId = 1, role = "admin", id = 1))
        shadowOf(app).grantPermissions(Manifest.permission.READ_MEDIA_IMAGES)
    }

    @After
    fun stop() {
        app.repository.activate(null)
        server.close()
    }

    private fun json(text: String) = MockResponse.Builder().body(text).build()

    private fun photo(id: Long, text: String = "photo $id", path: String = "DCIM/Camera/", modified: Long = id) {
        val bytes = text.toByteArray()
        gallery.photos[id] = PhonePhoto(id, "$id.jpg", path, 1000 + id, modified, bytes.size.toLong(), 1783852750000) to bytes
        shadowOf(app.contentResolver).registerInputStreamSupplier(PhonePhotos.uri(id)) { ByteArrayInputStream(bytes) }
    }

    /** Uploads what is waiting; whether it is to be tried again. */
    private fun run(): Boolean {
        var later: Result<Boolean>? = null
        app.scope.launch { later = runCatching { uploads.run() } }
        val until = System.currentTimeMillis() + 20_000
        while (later == null) {
            check(System.currentTimeMillis() < until) { "it does not end: ${uploads.state.value}, asked $asked" }
            shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(10))
            Thread.sleep(5)
        }
        return later!!.getOrThrow()
    }

    /** Waits until sending to the computer has come so far. */
    private fun until(what: (HandoverState?) -> Boolean): HandoverState? {
        val end = System.currentTimeMillis() + 20_000
        while (!what(handover.state.value)) {
            check(System.currentTimeMillis() < end) { "it stays at ${handover.state.value}, asked $asked" }
            shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(10))
            Thread.sleep(5)
        }
        return handover.state.value
    }

    private fun link(vararg hosts: String, key: String = KEY, fingerprint: String = PinnedTrustManager.fingerprint(cert.certificate.encoded)) =
        ComputerLink(hosts.toList(), server.port, fingerprint, key, "anna")

    private fun print(bytes: ByteArray) = fingerprint(bytes.size.toLong(), bytes.inputStream())

    private fun sha(text: String) = MessageDigest.getInstance("SHA-256").digest(text.toByteArray()).joinToString("") { "%02x".format(it) }

    @Test
    fun uploadsEachPhotoOnce() {
        for (i in 1L..25L) photo(i)
        photo(30, path = "Pictures/Messenger/")
        // One the player has from another device.
        stored[sha("photo 7")] = Triple(null, null, "photo 7".toByteArray())
        uploads.change { copy(on = true, since = 0) }
        assertFalse(run())
        assertEquals((1L..25L).map { sha("photo $it") }.toSet(), stored.keys.toSet())
        val (name, taken, bytes) = stored[sha("photo 3")]!!
        assertEquals("3.jpg", name)
        assertTrue("$taken", Regex("""\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d""").matches(taken!!))
        assertArrayEquals("photo 3".toByteArray(), bytes)
        assertNull(uploads.state.value.problem)
        assertEquals(25 to 0, uploads.state.value.run { uploaded to waiting })
        assertTrue(uploads.state.value.last > 0)

        // Nothing new: the player is not even asked.
        asked.clear()
        run()
        assertEquals(emptyList<String>(), asked)
        // A new one, and one that was changed.
        photo(26)
        photo(2, "photo 2, brighter", modified = 5000)
        run()
        assertTrue(sha("photo 26") in stored && sha("photo 2, brighter") in stored)
        assertEquals(1, asked.count { it == "POST /uploads" })
    }

    @Test
    fun doesNotSendAgainWhatThePlayerCannotRead() {
        photo(1)
        photo(2)
        refuse = { if (it == "2.jpg") 422 to "unreadable" else null }
        uploads.change { copy(on = true, since = 0) }
        assertFalse(run())
        assertEquals(setOf(sha("photo 1")), stored.keys.toSet())
        assertEquals(1 to 0, uploads.state.value.run { uploaded to waiting })
        asked.clear()
        run()
        assertEquals(emptyList<String>(), asked)
    }

    @Test
    fun goesOnAfterAProblem() {
        for (i in 1L..3L) photo(i)
        uploads.change { copy(on = true, since = 0) }
        // The latest one goes first; then the disk is full.
        refuse = { if (it == "3.jpg") null else 507 to "disk_full" }
        assertFalse(run())
        assertEquals(UploadProblem.DISK_FULL, uploads.state.value.problem)
        assertEquals(1 to 2, uploads.state.value.run { uploaded to waiting })
        refuse = { null }
        run()
        assertNull(uploads.state.value.problem)
        assertEquals(3, stored.size)
        // Away from home.
        photo(4)
        server.close()
        assertTrue(run())
        assertEquals(UploadProblem.UNREACHABLE, uploads.state.value.problem)
        assertEquals(1, uploads.state.value.waiting)
    }

    @Test
    fun saysWhatIsMissing() {
        photo(1)
        uploads.change { copy(on = true, since = 0) }
        shadowOf(app).denyPermissions(Manifest.permission.READ_MEDIA_IMAGES)
        run()
        assertEquals(UploadProblem.NO_ACCESS, uploads.state.value.problem)
        // Some photos only: those go, and it is said that new ones do not.
        shadowOf(app).grantPermissions(Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED)
        assertEquals(PhotoAccess.SOME, PhotoAccess.of(app))
        run()
        assertEquals(UploadProblem.SOME_ACCESS, uploads.state.value.problem)
        assertEquals(1, stored.size)
    }

    @Test
    fun sendsPhotosAsTheyAre() {
        fun both(id: Long) {
            photo(id, "photo $id without its place")
            shadowOf(app.contentResolver).registerInputStreamSupplier(MediaStore.setRequireOriginal(PhonePhotos.uri(id))) {
                if (id == 3L) throw UnsupportedOperationException("made up")
                ByteArrayInputStream("photo $id".toByteArray())
            }
        }
        uploads.change { copy(on = true, since = 0) }
        // Without the permission, as Android gives them; that is no problem to speak of.
        both(1)
        run()
        assertEquals(setOf(sha("photo 1 without its place")), stored.keys.toSet())
        assertNull(uploads.state.value.problem)
        assertEquals(PhotoAccess.ALL, PhotoAccess.of(app))
        // With it, the file as it is; where Android cannot give that, what it has.
        shadowOf(app).grantPermissions(Manifest.permission.ACCESS_MEDIA_LOCATION)
        both(2)
        both(3)
        run()
        assertEquals(setOf("photo 1 without its place", "photo 2", "photo 3 without its place").map(::sha).toSet(), stored.keys.toSet())
        assertArrayEquals("photo 2".toByteArray(), stored[sha("photo 2")]!!.third)
    }

    @Test
    fun asksAgainWhenAndroidMadeItsListAnew() {
        photo(1)
        uploads.change { copy(on = true, since = 0) }
        run()
        // The same number is another photo now, as old and as large.
        list = "2"
        photo(1, "photo A")
        run()
        assertEquals(setOf(sha("photo 1"), sha("photo A")), stored.keys.toSet())
    }

    @Test
    fun goesStraightToAComputer() {
        for (i in 1L..5L) photo(i)
        photo(6, path = "Pictures/Messenger/")
        stored[sha("photo 2")] = Triple(null, null, "photo 2".toByteArray())
        handover.choose(HandoverSince.EVER)
        // Of its addresses one is not nearby; the other answers.
        handover.open(link("203.0.113.7", "127.0.0.1"))
        val ready = until { it?.step == HandoverState.Step.READY }!!
        assertEquals(listOf(5, 5, 4), ready.run { listOf(photos, compared, missing) })
        assertEquals("nothing is sent before the user says so", 1, stored.size)
        // Without the messenger's folder; from another day on.
        handover.choose(HandoverSince.TODAY)
        assertEquals(0, until { it?.step == HandoverState.Step.DONE }!!.photos)
        handover.choose(HandoverSince.EVER)
        until { it?.step == HandoverState.Step.READY }
        refuse = { if (it == "4.jpg") 422 to "unreadable" else null }
        handover.send()
        val done = until { it?.step == HandoverState.Step.DONE }!!
        assertEquals(3 to 1, done.run { sent to refused })
        assertNull(done.problem)
        assertEquals(listOf(1L, 2L, 3L, 5L).map { sha("photo $it") }.toSet(), stored.keys.toSet())
        until { told.lastOrNull().orEmpty().contains("\"left\":0") && told.last().contains("\"photos\":3") }
        assertTrue("${told.first()}", "\"photos\":null" in told.first())
        // Another time only what is new; and what went to a computer still goes to the player.
        handover.close()
        assertNull(handover.state.value)
        photo(7)
        refuse = { null }
        handover.open(link("127.0.0.1"))
        assertEquals(2, until { it?.step == HandoverState.Step.READY }!!.missing)
        handover.close()
        asked.clear()
        uploads.change { copy(on = true, since = 0) }
        run()
        assertEquals(6 to 0, uploads.state.value.run { uploaded to waiting })
        assertEquals(6, stored.size)
    }

    @Test
    fun saysWhyItDoesNotGetToTheComputer() {
        photo(1)
        handover.choose(HandoverSince.EVER)
        fun problem(l: ComputerLink): HandoverProblem {
            handover.open(l)
            return until { it?.problem != null }!!.problem!!
        }
        assertEquals(HandoverProblem.NOT_NEAR, problem(link("203.0.113.7")))
        assertEquals(HandoverProblem.OLD_CODE, problem(link("127.0.0.1", key = "f".repeat(32))))
        // Another computer than that of the code.
        assertEquals(HandoverProblem.NO_ANSWER, problem(link("127.0.0.1", fingerprint = "0".repeat(64))))
        version = 3
        assertEquals(HandoverProblem.OTHER_VERSION, problem(link("127.0.0.1")))
        version = 2
        shadowOf(app).denyPermissions(Manifest.permission.READ_MEDIA_IMAGES)
        assertEquals(HandoverProblem.NO_ACCESS, problem(link("127.0.0.1")))
        assertEquals(0, stored.size)
        // Allowed after all; then its disk is full, for a while.
        shadowOf(app).grantPermissions(Manifest.permission.READ_MEDIA_IMAGES)
        handover.again()
        until { it?.step == HandoverState.Step.READY }
        refuse = { 507 to "disk_full" }
        handover.send()
        assertEquals(HandoverProblem.DISK_FULL, until { it?.problem != null }!!.problem)
        refuse = { null }
        handover.again()
        assertEquals(1, until { it?.step == HandoverState.Step.DONE }!!.sent)
        assertEquals(setOf(sha("photo 1")), stored.keys.toSet())
        handover.close()
    }

    @Test
    fun keepsWhatWasUploadedInAnOlderRecord() {
        app.openOrCreateDatabase("uploads.db", 0, null).use { db ->
            db.execSQL("CREATE TABLE photos(server INTEGER NOT NULL, id INTEGER NOT NULL, modified INTEGER NOT NULL, size INTEGER NOT NULL, there INTEGER NOT NULL, PRIMARY KEY(server, id)) WITHOUT ROWID")
            db.execSQL("INSERT INTO photos VALUES(1, 1, 1, 7, 1)")
            db.version = 1
        }
        app.getSharedPreferences("photo_uploads", 0).edit().putString("media", list).commit()
        photo(1)
        photo(2)
        uploads.change { copy(on = true, since = 0) }
        run()
        assertEquals(setOf(sha("photo 2")), stored.keys.toSet())
    }

    @Test
    fun hasItsJobsWhileItIsOn() {
        val jobs = app.getSystemService(JobScheduler::class.java)
        assertEquals(0, jobs.allPendingJobs.size)
        uploads.change { copy(on = true, since = 0) }
        assertEquals(3, jobs.allPendingJobs.size)
        assertNotNull(jobs.allPendingJobs.single { it.triggerContentUris != null })
        assertTrue(jobs.allPendingJobs.any { it.isPeriodic && it.isPersisted })
        uploads.change { copy(on = false) }
        assertEquals(0, jobs.allPendingJobs.size)
        assertFalse(run())
    }
}
