package io.github.hofheinz.prmp.data

import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.ComponentName
import android.content.Context
import io.github.hofheinz.prmp.app
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/**
 * Runs [PhotoUploads] in the background, with three jobs of Android's:
 *
 * - one that waits for new photos, and lasts until the device is started
 *   anew or it has run: it then has itself scheduled again, and the next one;
 * - one that uploads, once there is a network as wanted; not finding the
 *   player (away from home), it is tried again after half an hour, an hour, …;
 * - one that uploads a few times a day, whatever was missed. It outlasts a
 *   start of the device, and brings the first one back.
 */
class PhotoUploadJob : JobService() {
    private val running = HashMap<Int, Job>()

    override fun onStartJob(params: JobParameters): Boolean {
        val uploads = app.photoUploads
        val settings = uploads.settings.value
        if (!settings.on) return false
        if (params.jobId == WATCH) {
            uploads.photosCame()
            // Changes from here on go to the next one.
            watch(this)
            return false
        }
        if (params.jobId == REGULAR) schedule(this, settings, anew = false)
        running[params.jobId] = app.scope.launch {
            val later = uploads.run()
            running.remove(params.jobId)
            jobFinished(params, later && params.jobId == UPLOAD)
        }
        return true
    }

    /** Android wants it to end (no Wi-Fi any more, ten minutes over): go on another time. */
    override fun onStopJob(params: JobParameters): Boolean {
        running.remove(params.jobId)?.cancel()
        return app.photoUploads.settings.value.on
    }

    companion object {
        private const val WATCH = 701
        private const val UPLOAD = 702
        private const val REGULAR = 703
        private const val MINUTE = 60_000L

        private fun jobs(ctx: Context) = ctx.getSystemService(JobScheduler::class.java)
        private fun job(ctx: Context, id: Int) = JobInfo.Builder(id, ComponentName(ctx, PhotoUploadJob::class.java))
        private fun network(s: UploadSettings) = if (s.wifiOnly) JobInfo.NETWORK_TYPE_UNMETERED else JobInfo.NETWORK_TYPE_ANY

        /** The jobs [s] needs: those that are missing, or ([anew]) all of them, and an upload soon. */
        fun schedule(ctx: Context, s: UploadSettings, anew: Boolean) {
            val jobs = jobs(ctx)
            if (!s.on) {
                for (id in listOf(WATCH, UPLOAD, REGULAR)) jobs.cancel(id)
                return
            }
            if (anew || jobs.getPendingJob(WATCH) == null) watch(ctx)
            if (anew || jobs.getPendingJob(REGULAR) == null) {
                jobs.schedule(job(ctx, REGULAR).setPeriodic(6 * 60 * MINUTE).setRequiredNetworkType(network(s)).setPersisted(true).build())
            }
            if (anew) upload(ctx, s)
        }

        private fun watch(ctx: Context) {
            val photos = JobInfo.TriggerContentUri(PhonePhotos.uri, JobInfo.TriggerContentUri.FLAG_NOTIFY_FOR_DESCENDANTS)
            // Half a minute after the last photo of a series, at most five after the first.
            jobs(ctx).schedule(job(ctx, WATCH).addTriggerContentUri(photos).setTriggerContentUpdateDelay(MINUTE / 2).setTriggerContentMaxDelay(5 * MINUTE).build())
        }

        /** Upload as soon as there is a network for it. */
        fun upload(ctx: Context, s: UploadSettings) {
            jobs(ctx).schedule(
                job(ctx, UPLOAD).setRequiredNetworkType(network(s)).setBackoffCriteria(30 * MINUTE, JobInfo.BACKOFF_POLICY_LINEAR).setPersisted(true).build(),
            )
        }
    }
}
